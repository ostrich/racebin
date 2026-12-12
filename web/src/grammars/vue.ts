import { component } from "./component";

export default () => component("Vue", [{ begin: /\{\{/, end: /\}\}/, subLanguage: "javascript" }]);
