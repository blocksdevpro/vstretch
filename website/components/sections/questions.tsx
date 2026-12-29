import type { ReactNode } from "react";
import { Fold } from "@/components/fold";
import { repository } from "@/lib/site";
import section from "@/components/section.module.css";
import s from "./questions.module.css";

const link = section.link;
const QUESTIONS: { question: string; answer: ReactNode }[] = [
  { question: "Is this safe with Vanguard / VAC?", answer: <>vstretch changes Windows display settings and checks game names and focus. It does not read or write game memory, inject code, or modify game files. We cannot guarantee anti-cheat decisions or claim Riot/Valve approval. <a className={link} href={`${repository}/tree/main`}>Review the source</a>.</> },
  { question: "Do I still set my in-game resolution?", answer: <>Yes. Match it to your stretch preset. In VALORANT, also set <strong>Aspect Ratio Method</strong> to <strong>Fill</strong>. vstretch works on NVIDIA, AMD and Intel, and asks Windows to fill the screen. If you still see black bars, choose <strong>Full-screen</strong> scaling in NVIDIA Control Panel, <strong>GPU Scaling</strong> with <strong>Full Panel</strong> in AMD Software, or <strong>Stretched</strong> in Intel Graphics Software. It does not change hitboxes.</> },
  { question: "What happens when I Alt+Tab?", answer: <>Stretch stays active until the game closes. Turn on <strong>Go native on Alt+Tab</strong> on the Games page to go native when you switch away and stretch again when you return.</> },
  { question: "Can I switch by hand?", answer: <>Yes. Press <strong>Ctrl+Alt+S</strong> anywhere, use the switch in the window, or right-click the tray icon. If you do that during a game, vstretch leaves your choice alone until the game closes.</> },
  { question: "My size isn’t in the list.", answer: <>Then your monitor doesn’t offer it yet. On NVIDIA, press <strong>Add</strong> at the end of the Presets page. vstretch shows the size and asks if you want to keep it. Without an answer it goes back after 15 seconds. On AMD and Intel, add a custom resolution in AMD Software or Intel Graphics Software, and it shows up in vstretch. Intel may refuse that for a laptop’s built-in screen. Then use a size from the list.</> },
  { question: "Can it start with Windows?", answer: <>Yes, and it does by default. It waits in the tray. Turn it off on the General page and vstretch remembers that.</> },
];

export function Questions() {
  return (
    <section id="questions" aria-labelledby="questions-title" className={section.section}>
      <div className={`${section.inner} ${s.columns}`}>
        <div className={s.heading}>
          <h2 id="questions-title" className={section.title}>Good to know.</h2>
          <p className={section.lead}>Something else? <a className={link} href={`${repository}/issues`}>Ask on GitHub</a>.</p>
        </div>
        <div className={s.list}>{QUESTIONS.map(({ question, answer }) => <Fold key={question} title={question}><p>{answer}</p></Fold>)}</div>
      </div>
    </section>
  );
}
