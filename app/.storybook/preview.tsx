import type { Preview } from "@storybook/react";
import { I18nProvider } from "../src/lib/i18n";
import "../src/index.css";
const preview: Preview = {
  parameters: { backgrounds: { default: "carbon", values: [{ name: "carbon", value: "#08090b" }] }, layout: "padded" },
  decorators: [(Story) => <I18nProvider initial="es"><div className="text-steel-200"><Story /></div></I18nProvider>],
};
export default preview;
