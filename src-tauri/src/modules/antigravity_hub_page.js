() => {
  if (window.top !== window || location.hostname !== '127.0.0.1' || !location.port || location.port === '0') {
    return false;
  }
  // Older Hubs use HTTPS. Since 2.40 the Hub uses HTTP, as do local previews.
  // Only accept HTTP in a desktop window with the Hub's Electron preload bridges.
  return location.protocol === 'https:' ||
    (location.protocol === 'http:' && !!window.electronNative && !!window.nativeStorage);
}
