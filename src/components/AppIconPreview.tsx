import { APP_BRAND_NAME } from '../services/backend';
import pingEchoImg from '../assets/images/lagping_ping_echo_1798151002742.jpg';

/** Icono oficial elegido para LagPing ("Eco de lag a ping"). */
export const APP_ICON_IMAGE = pingEchoImg;

interface AppBrandIconProps {
  size?: number;
  className?: string;
}

/** Icono de marca de LagPing para cabecera, barra lateral, bandeja y favicon. */
export function AppBrandIcon({ size = 28, className = '' }: AppBrandIconProps) {
  const radius = size <= 20 ? 4 : size <= 32 ? 6 : size <= 64 ? 10 : 14;

  return (
    <img
      src={APP_ICON_IMAGE}
      alt={`Icono de ${APP_BRAND_NAME}`}
      width={size}
      height={size}
      referrerPolicy="no-referrer"
      className={`object-cover shrink-0 select-none ${className}`}
      style={{
        width: size,
        height: size,
        borderRadius: radius,
      }}
    />
  );
}
