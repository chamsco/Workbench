import { Github, Mail } from "icons";

export function Login({ name, linked }: { name?: string; linked?: boolean }) {
  return (
    <div className="login">
      <Github size={16} /> Sign in with Github
      <Mail size={16} /> Use email
    </div>
  );
}
