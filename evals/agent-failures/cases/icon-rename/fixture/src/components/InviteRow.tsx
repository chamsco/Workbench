import { Users, Github } from "icons";

export function InviteRow({ name, linked }: { name?: string; linked?: boolean }) {
  return (
    <div className="inviterow">
      <Users size={16} /> Invite from Github
      {linked && <Github size={12} />}
    </div>
  );
}
