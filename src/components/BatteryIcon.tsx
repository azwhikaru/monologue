import React from "react";
import { BatteryFull, BatteryLow, BatteryMedium, BatteryWarning } from "lucide-react";

interface BatteryIconProps {
  level: number;
  className?: string;
}

export const BatteryIcon: React.FC<BatteryIconProps> = ({ level, className }) => {
  if (level >= 75) return <BatteryFull className={className} />;
  if (level >= 40) return <BatteryMedium className={className} />;
  if (level >= 15) return <BatteryLow className={className} />;
  return <BatteryWarning className={className} />;
};
