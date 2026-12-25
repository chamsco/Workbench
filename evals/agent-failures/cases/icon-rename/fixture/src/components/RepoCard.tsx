import { Github, ArrowRight } from "icons";

export function RepoCard({ name, linked }: { name?: string; linked?: boolean }) {
  return (
    <div className="repocard">
      <Github size={18} /> <span title="Open on Github">{name}</span>
      <ArrowRight size={12} />
    </div>
  );
}
