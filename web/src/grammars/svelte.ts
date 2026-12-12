import { component } from "./component";

export default () =>
  component("Svelte", [
    { scope: "keyword", match: /\{[#:/@][a-z]+\b/ },
    { begin: /\{/, end: /\}/, subLanguage: "javascript" }
  ]);
