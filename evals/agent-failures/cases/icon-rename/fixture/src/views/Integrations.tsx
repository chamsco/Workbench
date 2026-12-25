import { Check, Github, Cloud } from "icons";

export function Integrations({ name, linked }: { name?: string; linked?: boolean }) {
  return (
    <div className="integrations">
      <Github size={20} /> <h3>GitHub</h3> <p>Connect your Github account to import repositories.</p>
      <Cloud size={20} /> <h3>Storage</h3>
    </div>
  );
}
