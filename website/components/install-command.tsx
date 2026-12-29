"use client";

import { useState } from "react";
import { installCommand, installShCommand } from "@/lib/site";
import { CopyButton } from "./copy-button";
import s from "./install-command.module.css";

const SHELLS = [
  { name: "PowerShell", command: installCommand },
  { name: "Git Bash", command: installShCommand },
];

export function InstallCommand() {
  const [index, setIndex] = useState(0);
  const { name, command } = SHELLS[index]!;
  const [start, end] = command.split("/install"); // a narrow line breaks before the file name
  return (
    <div className={s.card}>
      <div className={s.top}>
        <div role="group" aria-label="Where you run it" className={s.shells}>
          {SHELLS.map((shell, i) => <button key={shell.name} type="button" aria-pressed={i === index} onClick={() => setIndex(i)}>{shell.name}</button>)}
        </div>
        <CopyButton key={name} text={command} name={`the ${name} command`} from="install-command" />
      </div>
      <code id="install-command" className={s.command}>{start}<wbr />/install{end}</code>
    </div>
  );
}
