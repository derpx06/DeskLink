// What the visitor is on, so each gets their own download first. The one-line installers find the version and the processor themselves.
const ua = navigator.userAgent;
export const platform = /Android/i.test(ua) ? "android" : /iPhone|iPad|iPod/.test(ua) || (/Macintosh/.test(ua) && navigator.maxTouchPoints > 1) ? "ios" : /Windows NT/.test(ua) ? "windows" : /Macintosh/.test(ua) ? "mac" : "linux";

/** The app's page on Google Play, once it is public there (in closed testing on 31 December 2026). Empty: the site says "coming soon". */
export const STORE = "";
