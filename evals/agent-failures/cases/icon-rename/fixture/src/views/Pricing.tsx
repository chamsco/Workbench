import { Check, Star } from "icons";

export function Pricing({ name, linked }: { name?: string; linked?: boolean }) {
  return (
    <div className="pricing">
      <li><Check size={12} /> Github sync</li>
      <Star size={12} /> Popular
    </div>
  );
}
