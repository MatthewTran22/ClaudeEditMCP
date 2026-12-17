//! Knowing how big a part of the page is, and when it changes.

use leptos::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;

/// Calls `then(width, height)` now and whenever the element changes size. Stops with the component.
pub fn watch(node: NodeRef<leptos::html::Div>, then: impl Fn(f64, f64) + 'static) {
    let then = std::rc::Rc::new(then);
    Effect::new(move |_| {
        let Some(el) = node.get() else { return };
        let element: web_sys::Element = el.into();
        let (w, h) = (
            f64::from(element.client_width()),
            f64::from(element.client_height()),
        );
        then(w, h);
        let target = element.clone();
        let then = then.clone();
        let callback = Closure::<dyn FnMut(js_sys::Array)>::new(move |_| {
            then(
                f64::from(target.client_width()),
                f64::from(target.client_height()),
            );
        });
        let Ok(observer) = web_sys::ResizeObserver::new(callback.as_ref().unchecked_ref()) else {
            return;
        };
        observer.observe(&element);
        // The browser keeps `callback` for as long as the observer lives; that ends with the element.
        callback.forget();
        let observer = StoredValue::new_local(observer);
        on_cleanup(move || {
            if let Some(observer) = observer.try_get_value() {
                observer.disconnect();
            }
        });
    });
}
