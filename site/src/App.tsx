import Platter from "./components/Platter";
import { Cursor, Dial, Progress } from "./components/Chrome";
import Hero from "./components/Hero";
import { ConfirmDemo, Safety, Vision, WipeLab } from "./components/Sections1";
import { CliSection, FormatSection, GuiSection, HelperSection, RecoverSection } from "./components/Sections2";
import { Faq, Install, Quality, Roadmap } from "./components/Sections3";

export default function App() {
  return (<>
    <Progress /><Platter /><div className="grain" aria-hidden /><Cursor /><Dial />
    <main><Hero /><Vision /><Safety /><WipeLab /><ConfirmDemo /><FormatSection /><RecoverSection /><CliSection /><GuiSection /><HelperSection /><Quality /><Install /><Roadmap /><Faq /></main>
  </>);
}
