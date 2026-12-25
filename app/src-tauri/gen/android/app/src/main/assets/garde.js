// Exécuté avant tout autre script de la page (Page.kt). WebRTC parle en UDP sans passer par les barrières réseau
// d'Android : il disparaît. Un cadre vide (iframe) en donnerait un exemplaire neuf : aucun ne peut être créé.
// L'appli ne se sert ni de l'un ni des autres. Mesuré par l'essai « réseau de la page » (docs/ANDROID-ET-RELAIS.md, C).
(() => {
  "use strict";
  const lock = (o, k, value) => Object.defineProperty(o, k, { value, writable: false, configurable: false, enumerable: false });
  for (const n of ["RTCPeerConnection", "webkitRTCPeerConnection", "RTCDataChannel", "RTCIceTransport", "WebTransport", "XSLTProcessor",
    // Ceux-ci confient ce qu'on leur donne à une autre appli, le plus souvent aux services Google Play : lecture de codes et
    // de visages, voix, traduction, paiement, identifiants, notifications poussées, diffusion vers un téléviseur.
    "BarcodeDetector", "FaceDetector", "TextDetector", "SpeechRecognition", "webkitSpeechRecognition", "SpeechSynthesisUtterance",
    "speechSynthesis", "Translator", "LanguageDetector", "Summarizer", "Writer", "Rewriter", "Proofreader", "LanguageModel", "PaymentRequest",
    "PublicKeyCredential", "PasswordCredential", "FederatedCredential", "IdentityCredential", "OTPCredential", "DigitalCredential",
    "PushManager", "PresentationRequest", "RemotePlayback", "NDEFReader", "ContactsManager"]) {
    try { delete globalThis[n]; } catch {}
    try { lock(globalThis, n, undefined); } catch {}
  }
  // Même chose par `navigator` ; les clés de films (DRM) se demandent à un serveur de Google.
  for (const n of ["geolocation", "credentials", "contacts", "presentation", "share", "canShare", "requestMediaKeySystemAccess", "bluetooth", "usb", "ml"]) {
    try { delete Navigator.prototype[n]; } catch {}
    try { lock(Navigator.prototype, n, undefined); } catch {}
  }
  try { lock(HTMLMediaElement.prototype, "remote", undefined); } catch {}
  const test = Function.prototype.call.bind(RegExp.prototype.test);
  const apply = Reflect.apply;
  const text = String;
  const TAG = /^(?:[^:]*:)?(?:iframe|frame|frameset|object|embed|portal|fencedframe)$/i;
  const HTML = /<(?:[^\s<>/]*:)?(?:iframe|frame|object|embed|portal|fencedframe)/i;
  const no = () => { throw new TypeError("Les cadres sont interdits dans Declined."); };
  /** Remplace une fonction : l'argument `i` est lu une seule fois, contrôlé, puis transmis tel quel. */
  const guard = (o, k, i, bad) => {
    const real = o && o[k];
    if (typeof real !== "function") return;
    lock(o, k, function (...a) {
      if (a.length > i && a[i] !== null) {
        a[i] = text(a[i]);
        if (test(bad, a[i])) no();
      }
      return apply(real, this, a);
    });
  };
  const D = Document.prototype, E = Element.prototype;
  guard(D, "createElement", 0, TAG);
  guard(D, "createElementNS", 1, TAG);
  for (const k of ["write", "writeln"]) {
    const real = D[k];
    lock(D, k, function (...a) {
      const s = a.map(text).join("");
      if (test(HTML, s)) no();
      return apply(real, this, [s]);
    });
  }
  guard(E, "insertAdjacentHTML", 1, HTML);
  guard(E, "setHTMLUnsafe", 0, HTML);
  guard(ShadowRoot.prototype, "setHTMLUnsafe", 0, HTML);
  guard(Document, "parseHTMLUnsafe", 0, HTML);
  guard(Range.prototype, "createContextualFragment", 0, HTML);
  // En XML, une entité pourrait cacher la balise : seul le HTML reste possible.
  const parse = DOMParser.prototype.parseFromString;
  lock(DOMParser.prototype, "parseFromString", function (s, type) {
    s = text(s);
    if (text(type) !== "text/html" || test(HTML, s)) no();
    return apply(parse, this, [s, "text/html"]);
  });
  for (const [o, k] of [[E, "innerHTML"], [E, "outerHTML"], [ShadowRoot.prototype, "innerHTML"]]) {
    const d = Object.getOwnPropertyDescriptor(o, k);
    if (!d || !d.set) continue;
    Object.defineProperty(o, k, {
      get: d.get,
      set(v) {
        const s = v === null ? "" : text(v);
        if (test(HTML, s)) no();
        apply(d.set, this, [s]);
      },
      configurable: false,
      enumerable: d.enumerable,
    });
  }
  // Un document XML reçu par ces deux-là échapperait au contrôle ; l'appli n'en lit aucun.
  try { delete globalThis.XMLHttpRequest; lock(globalThis, "XMLHttpRequest", undefined); } catch {}
  try { lock(globalThis, "open", () => null); } catch {}
})();
