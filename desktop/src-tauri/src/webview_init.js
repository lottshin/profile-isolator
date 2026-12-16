// Consistent subtle scrollbars across WebView2 (Windows), WebKit (macOS), and WebKitGTK (Linux).
// Targets generic scrollable containers ([data-scroll], textarea, pre) without coupling to legacy classes.
(function () {
  var css =
    "[data-scroll],textarea,pre{scrollbar-width:thin;}" +
    "[data-scroll]::-webkit-scrollbar,textarea::-webkit-scrollbar,pre::-webkit-scrollbar{width:8px;height:8px;}" +
    "[data-scroll]::-webkit-scrollbar-track,textarea::-webkit-scrollbar-track,pre::-webkit-scrollbar-track{background:transparent;}" +
    "[data-scroll]::-webkit-scrollbar-thumb,textarea::-webkit-scrollbar-thumb,pre::-webkit-scrollbar-thumb{" +
    "background:rgba(15,23,42,0.18);border-radius:99px;border:2px solid transparent;background-clip:padding-box;}" +
    "[data-scroll]::-webkit-scrollbar-thumb:hover,textarea::-webkit-scrollbar-thumb:hover,pre::-webkit-scrollbar-thumb:hover{" +
    "background:rgba(15,23,42,0.32);border:2px solid transparent;background-clip:padding-box;}" +
    ':root[data-theme="dark"] [data-scroll]::-webkit-scrollbar-thumb,' +
    ':root[data-theme="dark"] textarea::-webkit-scrollbar-thumb,' +
    ':root[data-theme="dark"] pre::-webkit-scrollbar-thumb{' +
    "background:rgba(226,232,240,0.16);border-radius:99px;border:2px solid transparent;background-clip:padding-box;}" +
    ':root[data-theme="dark"] [data-scroll]::-webkit-scrollbar-thumb:hover,' +
    ':root[data-theme="dark"] textarea::-webkit-scrollbar-thumb:hover,' +
    ':root[data-theme="dark"] pre::-webkit-scrollbar-thumb:hover{' +
    "background:rgba(226,232,240,0.28);border:2px solid transparent;background-clip:padding-box;}";

  function inject() {
    if (document.getElementById("pi-scrollbar-fix")) return;
    var style = document.createElement("style");
    style.id = "pi-scrollbar-fix";
    style.textContent = css;
    (document.head || document.documentElement).appendChild(style);
  }

  inject();
  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", inject);
  }
})();
