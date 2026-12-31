use std::collections::VecDeque;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpStream, ToSocketAddrs};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use crate::backend::now_ms;
use crate::models::{ProbeMethod, ProbeResult, ProbeTarget, ProtocolType};

/// Cantidad de sondas enviadas por equipo en cada ciclo de sondeo real.
pub const PROBES_PER_CYCLE: usize = 3;
/// Tiempo máximo de espera por sonda ICMP (ms).
#[cfg(target_os = "windows")]
const ICMP_TIMEOUT_MS: u32 = 900;
/// Tiempo máximo de espera por intento de conexión TCP de respaldo (ms).
const TCP_TIMEOUT_MS: u64 = 900;
/// Pausa breve entre sondas consecutivas dentro del mismo ciclo.
const INTER_PROBE_DELAY_MS: u64 = 80;

/// Máximo de hilos simultáneos por oleada para evitar saturar en listas grandes.
const MAX_CONCURRENT_WORKERS: usize = 16;

/// Agrega los tiempos de respuesta (ms) de un ciclo de sondas.
/// Devuelve `(latencia_media_ms, jitter_ms, perdida_pct)`.
pub fn aggregate_probe_samples(rtts: &[f64], total_probes: usize) -> (Option<f64>, f64, f64) {
    let total = total_probes.max(1);
    let ok = rtts.len();
    let failed = total.saturating_sub(ok);
    let loss_pct = ((failed as f64) / (total as f64) * 100.0).clamp(0.0, 100.0);

    if ok == 0 {
        return (None, 0.0, 100.0);
    }

    let sum: f64 = rtts.iter().sum();
    let avg = sum / (ok as f64);

    let jitter = if ok >= 2 {
        let mut diff_sum = 0.0;
        for w in rtts.windows(2) {
            diff_sum += (w[1] - w[0]).abs();
        }
        diff_sum / ((ok - 1) as f64)
    } else {
        0.0
    };

    (Some((avg * 10.0).round() / 10.0), (jitter * 10.0).round() / 10.0, (loss_pct * 10.0).round() / 10.0)
}

/// Resuelve los puertos TCP candidatos para respaldo cuando ICMP falla o no está disponible.
pub fn fallback_tcp_ports(configured_port: u16, protocol: ProtocolType) -> Vec<u16> {
    if configured_port > 0 {
        return vec![configured_port];
    }
    match protocol {
        ProtocolType::Ssh => vec![22],
        ProtocolType::ApiMikrotik => vec![8728, 8291, 22],
        ProtocolType::ApiUbnt => vec![443, 80, 22],
        ProtocolType::Icmp => vec![443, 80, 22],
    }
}

const DNS_TIMEOUT_MS: u64 = 3_000;

fn resolve_ip(host: &str) -> Option<IpAddr> {
    let clean = host.trim();
    if clean.is_empty() {
        return None;
    }
    if let Ok(ip) = clean.parse::<IpAddr>() {
        return Some(ip);
    }
    let host_owned = clean.to_string();
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let res = (host_owned.as_str(), 0)
            .to_socket_addrs()
            .ok()
            .and_then(|mut iter| {
                // Priorizar IPv4 para compatibilidad con IcmpSendEcho
                let addrs: Vec<SocketAddr> = iter.by_ref().collect();
                addrs
                    .iter()
                    .find(|a| a.is_ipv4())
                    .or_else(|| addrs.first())
                    .map(|a| a.ip())
            });
        let _ = tx.send(res);
    });
    rx.recv_timeout(Duration::from_millis(DNS_TIMEOUT_MS))
        .ok()
        .flatten()
}

fn probe_tcp_once(ip: IpAddr, port: u16) -> Option<f64> {
    let addr = SocketAddr::new(ip, port);
    let start = Instant::now();
    match TcpStream::connect_timeout(&addr, Duration::from_millis(TCP_TIMEOUT_MS)) {
        Ok(_stream) => {
            let ms = start.elapsed().as_secs_f64() * 1000.0;
            Some(ms.max(0.1))
        }
        Err(_) => None,
    }
}

#[cfg(target_os = "windows")]
fn probe_icmp_ipv4_once(ipv4: Ipv4Addr) -> Option<f64> {
    use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
    use windows_sys::Win32::NetworkManagement::IpHelper::{
        IcmpCloseHandle, IcmpCreateFile, IcmpSendEcho, ICMP_ECHO_REPLY,
    };

    unsafe {
        let handle = IcmpCreateFile();
        if handle == INVALID_HANDLE_VALUE || handle.is_null() {
            return None;
        }

        let dest_addr: u32 = u32::from_ne_bytes(ipv4.octets());
        let send_data: [u8; 16] = *b"LagPingProbe0001";
        let reply_size = std::mem::size_of::<ICMP_ECHO_REPLY>() + send_data.len() + 16;
        let mut reply_buf = vec![0u64; (reply_size + 7) / 8];
        let reply_bytes = (reply_buf.len() * std::mem::size_of::<u64>()) as u32;

        let start = Instant::now();
        let count = IcmpSendEcho(
            handle,
            dest_addr,
            send_data.as_ptr() as *const _,
            send_data.len() as u16,
            std::ptr::null(),
            reply_buf.as_mut_ptr() as *mut _,
            reply_bytes,
            ICMP_TIMEOUT_MS,
        );
        let elapsed_ms = start.elapsed().as_secs_f64() * 1000.0;

        let result = if count > 0 {
            let reply = &*(reply_buf.as_ptr() as *const ICMP_ECHO_REPLY);
            // IP_SUCCESS == 0; otras respuestas (TTL expirado / destino inalcanzable) no cuentan como éxito
            if reply.Status == 0 {
                let rtt = if reply.RoundTripTime > 0 {
                    reply.RoundTripTime as f64
                } else {
                    elapsed_ms.max(0.1)
                };
                Some(rtt)
            } else {
                None
            }
        } else {
            None
        };

        IcmpCloseHandle(handle);
        result
    }
}

#[cfg(not(target_os = "windows"))]
fn probe_icmp_ipv4_once(_ipv4: Ipv4Addr) -> Option<f64> {
    None
}

/// Ejecuta un ciclo real de 3 sondas para un equipo o destino:
/// 1) Resuelve DNS (y distingue errores DNS para destinos por dominio).
/// 2) Intenta ICMP nativo de Windows (si es IPv4).
/// 3) Si ICMP devuelve 100% pérdida (o no está disponible), prueba respaldo TCP.
/// La latencia externa queda en `None` en el backend hasta integrar SSH real.
pub fn probe_device(target: &ProbeTarget) -> ProbeResult {
    let ts = now_ms();
    let Some(ip) = resolve_ip(&target.host) else {
        let dns_err = if target.is_domain_target || target.host.trim().parse::<IpAddr>().is_err() {
            Some(format!("No se pudo resolver {}", target.host.trim()))
        } else {
            Some("Dirección inválida".to_string())
        };
        return ProbeResult {
            device_id: target.device_id.clone(),
            local_ms: None,
            jitter_ms: 0.0,
            packet_loss_pct: 100.0,
            method: ProbeMethod::None,
            resolved_ip: None,
            dns_error: dns_err,
            ts,
        };
    };
    let resolved_ip_str = Some(ip.to_string());

    // Paso 1: 3 sondas ICMP nativas (solo IPv4 en Windows)
    if let IpAddr::V4(ipv4) = ip {
        let mut icmp_rtts = Vec::with_capacity(PROBES_PER_CYCLE);
        for i in 0..PROBES_PER_CYCLE {
            if let Some(rtt) = probe_icmp_ipv4_once(ipv4) {
                icmp_rtts.push(rtt);
            }
            if i + 1 < PROBES_PER_CYCLE {
                thread::sleep(Duration::from_millis(INTER_PROBE_DELAY_MS));
            }
        }
        if !icmp_rtts.is_empty() {
            let (avg_ms, jitter_ms, loss_pct) = aggregate_probe_samples(&icmp_rtts, PROBES_PER_CYCLE);
            return ProbeResult {
                device_id: target.device_id.clone(),
                local_ms: avg_ms,
                jitter_ms,
                packet_loss_pct: loss_pct,
                method: ProbeMethod::Icmp,
                resolved_ip: resolved_ip_str,
                dns_error: None,
                ts: now_ms(),
            };
        }
    }

    // Paso 2: respaldo TCP al puerto configurado (o puertos típicos del protocolo)
    let ports = fallback_tcp_ports(target.port, target.protocol);
    for port in ports {
        let mut tcp_rtts = Vec::with_capacity(PROBES_PER_CYCLE);
        for i in 0..PROBES_PER_CYCLE {
            if let Some(rtt) = probe_tcp_once(ip, port) {
                tcp_rtts.push(rtt);
            } else if i == 0 && tcp_rtts.is_empty() {
                // Si el primer intento TCP falla en este puerto candidato, pasar al siguiente puerto
                break;
            }
            if i + 1 < PROBES_PER_CYCLE {
                thread::sleep(Duration::from_millis(INTER_PROBE_DELAY_MS));
            }
        }
        if !tcp_rtts.is_empty() {
            let (avg_ms, jitter_ms, loss_pct) = aggregate_probe_samples(&tcp_rtts, PROBES_PER_CYCLE);
            return ProbeResult {
                device_id: target.device_id.clone(),
                local_ms: avg_ms,
                jitter_ms,
                packet_loss_pct: loss_pct,
                method: ProbeMethod::Tcp,
                resolved_ip: resolved_ip_str,
                dns_error: None,
                ts: now_ms(),
            };
        }
    }

    ProbeResult {
        device_id: target.device_id.clone(),
        local_ms: None,
        jitter_ms: 0.0,
        packet_loss_pct: 100.0,
        method: ProbeMethod::None,
        resolved_ip: resolved_ip_str,
        dns_error: None,
        ts: now_ms(),
    }
}

/// Lanza un lote de sondeo real usando un pool fijo de trabajadores sin barrera por lotes.
#[allow(dead_code)]
pub fn spawn_probe_batch(targets: Vec<ProbeTarget>) -> Receiver<Vec<ProbeResult>> {
    spawn_probe_batch_with_notify(targets, None)
}

pub fn spawn_probe_batch_with_notify(
    targets: Vec<ProbeTarget>,
    notify: Option<Arc<dyn Fn() + Send + Sync>>,
) -> Receiver<Vec<ProbeResult>> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let total = targets.len();
        if total == 0 {
            let _ = tx.send(Vec::new());
            if let Some(n) = notify {
                n();
            }
            return;
        }
        let workers = total.min(MAX_CONCURRENT_WORKERS).max(1);
        let queue = Arc::new(Mutex::new(VecDeque::from(targets)));
        let results = Arc::new(Mutex::new(Vec::with_capacity(total)));
        let mut handles = Vec::with_capacity(workers);
        for _ in 0..workers {
            let q = queue.clone();
            let r = results.clone();
            handles.push(thread::spawn(move || loop {
                let next = q.lock().ok().and_then(|mut d| d.pop_front());
                let Some(target) = next else {
                    break;
                };
                let res = probe_device(&target);
                if let Ok(mut out) = r.lock() {
                    out.push(res);
                }
            }));
        }
        for h in handles {
            let _ = h.join();
        }
        let collected = results
            .lock()
            .map(|mut v| std::mem::take(&mut *v))
            .unwrap_or_default();
        let _ = tx.send(collected);
        if let Some(n) = notify {
            n();
        }
    });
    rx
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aggregate_full_success_computes_avg_and_jitter() {
        let (avg, jitter, loss) = aggregate_probe_samples(&[10.0, 14.0, 12.0], 3);
        assert_eq!(avg, Some(12.0));
        // |14-10|=4, |12-14|=2 -> media 3.0
        assert_eq!(jitter, 3.0);
        assert_eq!(loss, 0.0);
    }

    #[test]
    fn aggregate_partial_loss_is_exact() {
        let (avg, jitter, loss) = aggregate_probe_samples(&[20.0, 22.0], 3);
        assert_eq!(avg, Some(21.0));
        assert_eq!(jitter, 2.0);
        assert!((loss - 33.3).abs() < 0.2);

        let (avg2, jitter2, loss2) = aggregate_probe_samples(&[15.5], 3);
        assert_eq!(avg2, Some(15.5));
        assert_eq!(jitter2, 0.0);
        assert!((loss2 - 66.7).abs() < 0.2);
    }

    #[test]
    fn aggregate_all_failed_returns_100_loss() {
        let (avg, jitter, loss) = aggregate_probe_samples(&[], 3);
        assert_eq!(avg, None);
        assert_eq!(jitter, 0.0);
        assert_eq!(loss, 100.0);
    }

    #[test]
    fn fallback_ports_respects_configured_port() {
        assert_eq!(fallback_tcp_ports(2222, ProtocolType::Ssh), vec![2222]);
        assert_eq!(fallback_tcp_ports(0, ProtocolType::Ssh), vec![22]);
        assert!(fallback_tcp_ports(0, ProtocolType::ApiMikrotik).contains(&8728));
    }

    #[test]
    fn unresolvable_domain_target_reports_dns_error() {
        let target = ProbeTarget {
            device_id: "dev-dns-fail".into(),
            host: "dominio-inexistente.invalid".into(),
            port: 0,
            protocol: ProtocolType::Icmp,
            is_domain_target: true,
        };
        let res = probe_device(&target);
        assert_eq!(res.local_ms, None);
        assert_eq!(res.packet_loss_pct, 100.0);
        assert!(res.resolved_ip.is_none());
        assert!(res.dns_error.as_deref().unwrap_or("").contains("No se pudo resolver"));
    }
}
