# LagPing — Versión Nativa (Rust + Slint)

Esta carpeta contiene el port nativo de **LagPing** a **Rust + Slint** (sin WebView2, mínimo consumo de RAM), junto con la compilación automática para Windows 11 en **GitHub Actions**.

## Cómo compilar y descargar sin instalar nada en tu PC

1. Sube este proyecto a tu cuenta de GitHub.
2. En tu repositorio, ve a la pestaña **Actions**.
3. Selecciona **Compilar LagPing Windows (Rust + Slint)** y pulsa **Run workflow** (también corre automáticamente en cada `push` a `main`).
4. Al terminar, en la sección **Artifacts** podrás descargar tres paquetes:
   - **LagPing-Instalador-Windows**: asistente en español (`LagPing-Setup-0.1.0.exe`).
   - **LagPing-Portatil-Windows**: ejecutable único portátil (`lagping.exe`).
   - **LagPing-Capturas-UI**: 10 capturas PNG de todas las vistas en modo oscuro y claro para comparar visualmente contra el prototipo web.

## Qué incluye esta primera versión

- Interfaz Fluent Windows 11 en Slint: **Equipos (Dashboard)**, **Topología**, **Terminal SSH**, **Eventos**, **Ajustes**, inspector lateral deslizable, modales de equipos y grupos, y vista previa de bandeja.
- Icono oficial **Eco de lag a ping** convertido automáticamente a `.ico` multi-resolución durante el build en GitHub.
- Motor de negocio portado desde el prototipo web con datos demo, persistencia local JSON sin contraseñas y pruebas unitarias (`cargo test`).
- Modo headless `--snapshot <carpeta>` para renderizar las 10 capturas PNG sin GPU ni monitor.
