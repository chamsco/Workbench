import { Github } from "icons";

export function Footer({ name, linked }: { name?: string; linked?: boolean }) {
  return (
    <div className="footer">
      <a href="https://github.com/acme" aria-label="Github"><Github size={14} /></a>
      <p>Star us on GitHub</p>
    </div>
  );
}
