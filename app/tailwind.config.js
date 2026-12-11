/** Forge / cyber-industrial palette: carbon blacks, molten orange, cyan signal. */
export default {
  content: ["./index.html", "./src/**/*.{ts,tsx}", "./.storybook/**/*.{ts,tsx}"],
  theme: {
    extend: {
      colors: {
        carbon: { 950: "#08090b", 900: "#0d0f12", 800: "#14171c", 700: "#1c2027", 600: "#272c35", 500: "#3a414d" },
        ember: { 300: "#ffb067", 400: "#ff8a2b", 500: "#ff6a00", 600: "#d9540a" },
        signal: { 400: "#35e0d0", 500: "#14c4b4" },
        danger: { 400: "#ff4d5e", 500: "#e5283c" },
        ok: { 400: "#5be584" },
        steel: { 200: "#d6dbe3", 300: "#aab2bf", 400: "#7d8696" },
      },
      fontFamily: { mono: ["JetBrains Mono", "ui-monospace", "SFMono-Regular", "Menlo", "monospace"], sans: ["Inter", "system-ui", "sans-serif"] },
      boxShadow: { forge: "0 0 0 1px rgba(255,106,0,.35), 0 0 24px rgba(255,106,0,.18)" },
    },
  },
  plugins: [],
};
