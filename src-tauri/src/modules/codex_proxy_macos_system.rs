use core_foundation::{
    array::{CFArray, CFArrayRef},
    base::{CFType, TCFType},
    dictionary::{CFDictionary, CFDictionaryRef},
    error::CFErrorRef,
    number::CFNumber,
    runloop::{
        kCFRunLoopDefaultMode, CFRunLoop, CFRunLoopSource, CFRunLoopSourceInvalidate,
        CFRunLoopSourceRef,
    },
    string::{CFString, CFStringRef},
    url::{CFURLCreateWithString, CFURLRef, CFURL},
};
use std::{cell::Cell, ffi::c_void, ptr, time::Duration};
use url::{Host, Url};

const UNKNOWN: &str = "PROXY_COUNTRY_ROUTE_UNKNOWN";

#[repr(C)]
struct ProxyContext {
    version: isize,
    info: *mut c_void,
    retain: Option<unsafe extern "C" fn(*const c_void) -> *const c_void>,
    release: Option<unsafe extern "C" fn(*const c_void)>,
    copy_description: Option<unsafe extern "C" fn(*const c_void) -> CFStringRef>,
}

type ProxyCallback = unsafe extern "C" fn(*mut c_void, CFArrayRef, CFErrorRef);

#[link(name = "CFNetwork", kind = "framework")]
unsafe extern "C" {
    fn CFNetworkCopySystemProxySettings() -> CFDictionaryRef;
    fn CFNetworkCopyProxiesForURL(url: CFURLRef, settings: CFDictionaryRef) -> CFArrayRef;
    fn CFNetworkExecuteProxyAutoConfigurationURL(
        pac: CFURLRef,
        url: CFURLRef,
        callback: ProxyCallback,
        context: *mut ProxyContext,
    ) -> CFRunLoopSourceRef;
    fn CFNetworkExecuteProxyAutoConfigurationScript(
        pac: CFStringRef,
        url: CFURLRef,
        callback: ProxyCallback,
        context: *mut ProxyContext,
    ) -> CFRunLoopSourceRef;
    static kCFProxyTypeKey: CFStringRef;
    static kCFProxyHostNameKey: CFStringRef;
    static kCFProxyPortNumberKey: CFStringRef;
    static kCFProxyAutoConfigurationURLKey: CFStringRef;
    static kCFProxyAutoConfigurationJavaScriptKey: CFStringRef;
    static kCFProxyTypeNone: CFStringRef;
    static kCFProxyTypeHTTP: CFStringRef;
    static kCFProxyTypeHTTPS: CFStringRef;
    static kCFProxyTypeSOCKS: CFStringRef;
    static kCFProxyTypeAutoConfigurationURL: CFStringRef;
    static kCFProxyTypeAutoConfigurationJavaScript: CFStringRef;
}

pub(super) fn proxy_for_url(target: &str) -> Result<Option<String>, String> {
    let target = CFString::new(target);
    // All objects returned by Create/Copy are owned by this call.
    let (target, proxies) = unsafe {
        let url = CFURLCreateWithString(ptr::null(), target.as_concrete_TypeRef(), ptr::null());
        if url.is_null() {
            return Err(UNKNOWN.into());
        }
        let url = CFURL::wrap_under_create_rule(url);
        let settings = CFNetworkCopySystemProxySettings();
        if settings.is_null() {
            return Err(UNKNOWN.into());
        }
        let settings = CFDictionary::<CFString, CFType>::wrap_under_create_rule(settings);
        let proxies =
            CFNetworkCopyProxiesForURL(url.as_concrete_TypeRef(), settings.as_concrete_TypeRef());
        if proxies.is_null() {
            return Err(UNKNOWN.into());
        }
        (url, CFArray::<CFType>::wrap_under_create_rule(proxies))
    };
    let first = first_proxy(&proxies)?;
    let kind = proxy_type(&first)?;
    // The system selects the proxy (including exceptions) for this exact URL.
    // Probe its preferred route and surface a failure if that route is unreachable.
    unsafe {
        if matches_cf_string(&kind, kCFProxyTypeAutoConfigurationURL) {
            let pac = value(&first, kCFProxyAutoConfigurationURLKey)
                .and_then(|value| value.downcast::<CFURL>())
                .ok_or(UNKNOWN)?;
            return endpoint(&first_proxy(&evaluate_pac(|context| {
                CFNetworkExecuteProxyAutoConfigurationURL(
                    pac.as_concrete_TypeRef(),
                    target.as_concrete_TypeRef(),
                    pac_complete,
                    context,
                )
            })?)?);
        }
        if matches_cf_string(&kind, kCFProxyTypeAutoConfigurationJavaScript) {
            let pac = value(&first, kCFProxyAutoConfigurationJavaScriptKey)
                .and_then(|value| value.downcast::<CFString>())
                .ok_or(UNKNOWN)?;
            return endpoint(&first_proxy(&evaluate_pac(|context| {
                CFNetworkExecuteProxyAutoConfigurationScript(
                    pac.as_concrete_TypeRef(),
                    target.as_concrete_TypeRef(),
                    pac_complete,
                    context,
                )
            })?)?);
        }
    }
    endpoint(&first)
}

type Proxy = CFDictionary<CFString, CFType>;

fn first_proxy(proxies: &CFArray<CFType>) -> Result<Proxy, String> {
    let entry = proxies
        .get(0)
        .and_then(|value| value.downcast::<CFDictionary>())
        .ok_or(UNKNOWN)?;
    // CFNetwork documents these proxy dictionaries as CFString-keyed.
    Ok(unsafe { Proxy::wrap_under_get_rule(entry.as_concrete_TypeRef()) })
}

fn value(proxy: &Proxy, key: CFStringRef) -> Option<CFType> {
    // All keys here are system-owned constants and the dictionary retains its values.
    let key = unsafe { CFString::wrap_under_get_rule(key) };
    proxy.find(&key).map(|value| (*value).clone())
}

fn proxy_type(proxy: &Proxy) -> Result<CFString, String> {
    value(proxy, unsafe { kCFProxyTypeKey })
        .and_then(|value| value.downcast::<CFString>())
        .ok_or_else(|| UNKNOWN.into())
}

fn matches_cf_string(value: &CFString, expected: CFStringRef) -> bool {
    *value == unsafe { CFString::wrap_under_get_rule(expected) }
}

fn endpoint(proxy: &Proxy) -> Result<Option<String>, String> {
    let kind = proxy_type(proxy)?;
    let scheme = unsafe {
        if matches_cf_string(&kind, kCFProxyTypeNone) {
            return Ok(None);
        }
        if matches_cf_string(&kind, kCFProxyTypeSOCKS) {
            "socks5h"
        } else if matches_cf_string(&kind, kCFProxyTypeHTTP)
            || matches_cf_string(&kind, kCFProxyTypeHTTPS)
        {
            "http"
        } else {
            return Err(UNKNOWN.into());
        }
    };
    let host = value(proxy, unsafe { kCFProxyHostNameKey })
        .and_then(|value| value.downcast::<CFString>())
        .ok_or(UNKNOWN)?;
    let host = host.to_string();
    let port = value(proxy, unsafe { kCFProxyPortNumberKey })
        .and_then(|value| value.downcast::<CFNumber>())
        .and_then(|value| value.to_i32())
        .and_then(|port| u16::try_from(port).ok())
        .filter(|port| *port != 0)
        .ok_or(UNKNOWN)?;
    let host = if host.contains(':') && !host.starts_with('[') {
        format!("[{host}]")
    } else {
        host
    };
    let host = Host::parse(&host).map_err(|_| UNKNOWN)?;
    Url::parse(&format!("{scheme}://{host}:{port}"))
        .map(|url| Some(url.to_string()))
        .map_err(|_| UNKNOWN.into())
}

fn evaluate_pac(
    start: impl FnOnce(*mut ProxyContext) -> CFRunLoopSourceRef,
) -> Result<CFArray<CFType>, String> {
    let result: Cell<Option<CFArray<CFType>>> = Cell::new(None);
    let mut context = ProxyContext {
        version: 0,
        info: ptr::from_ref(&result).cast_mut().cast(),
        retain: None,
        release: None,
        copy_description: None,
    };
    let source = start(&mut context);
    if source.is_null() {
        return Err(UNKNOWN.into());
    }
    let source = unsafe { CFRunLoopSource::wrap_under_create_rule(source) };
    let mode = unsafe { kCFRunLoopDefaultMode };
    let run_loop = CFRunLoop::get_current();
    // Only this thread dispatches the callback. Invalidate before the stack context goes away.
    run_loop.add_source(&source, mode);
    CFRunLoop::run_in_mode(mode, Duration::from_secs(4), false);
    unsafe { CFRunLoopSourceInvalidate(source.as_concrete_TypeRef()) };
    result.into_inner().ok_or_else(|| UNKNOWN.into())
}

unsafe extern "C" fn pac_complete(info: *mut c_void, proxies: CFArrayRef, error: CFErrorRef) {
    if error.is_null() && !proxies.is_null() {
        let result = unsafe { &*info.cast::<Cell<Option<CFArray<CFType>>>>() };
        result.set(Some(unsafe { CFArray::wrap_under_get_rule(proxies) }));
    }
    CFRunLoop::get_current().stop();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn system_proxy_honors_target_exceptions() {
        let settings = CFDictionary::from_CFType_pairs(&[
            (CFString::new("HTTPSEnable"), CFNumber::from(1).as_CFType()),
            (
                CFString::new("HTTPSProxy"),
                CFString::new("127.0.0.1").as_CFType(),
            ),
            (CFString::new("HTTPSPort"), CFNumber::from(9011).as_CFType()),
            (
                CFString::new("ExceptionsList"),
                CFArray::from_CFTypes(&[CFString::new("example.test")]).as_CFType(),
            ),
        ]);
        for (target, expected) in [
            (
                "https://chatgpt.com/cdn-cgi/trace",
                Some("http://127.0.0.1:9011/"),
            ),
            ("https://example.test/", None),
        ] {
            let target = CFString::new(target);
            let routes = unsafe {
                let target = CFURL::wrap_under_create_rule(CFURLCreateWithString(
                    ptr::null(),
                    target.as_concrete_TypeRef(),
                    ptr::null(),
                ));
                CFArray::<CFType>::wrap_under_create_rule(CFNetworkCopyProxiesForURL(
                    target.as_concrete_TypeRef(),
                    settings.as_concrete_TypeRef(),
                ))
            };
            let preferred = first_proxy(&routes).expect("system settings resolved a route");
            assert_eq!(endpoint(&preferred).unwrap().as_deref(), expected);
        }
    }

    #[test]
    fn pac_uses_the_first_route_for_the_request_host() {
        let script = CFString::new(
            "function FindProxyForURL(url, host) { return host === 'chatgpt.com' ? \
             'PROXY 127.0.0.1:9011; DIRECT' : 'DIRECT'; }",
        );
        for (target, expected) in [
            (
                "https://chatgpt.com/cdn-cgi/trace",
                Some("http://127.0.0.1:9011/"),
            ),
            ("https://example.test/", None),
        ] {
            let target = CFString::new(target);
            let target = unsafe {
                CFURL::wrap_under_create_rule(CFURLCreateWithString(
                    ptr::null(),
                    target.as_concrete_TypeRef(),
                    ptr::null(),
                ))
            };
            let routes = evaluate_pac(|context| unsafe {
                CFNetworkExecuteProxyAutoConfigurationScript(
                    script.as_concrete_TypeRef(),
                    target.as_concrete_TypeRef(),
                    pac_complete,
                    context,
                )
            })
            .expect("resolve local PAC fixture");
            let preferred = first_proxy(&routes).expect("PAC resolved a route");
            assert_eq!(endpoint(&preferred).unwrap().as_deref(), expected);
        }
    }
}
