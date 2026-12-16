//! Impresión local de la Nota (Zapdos Notes, HU-01). WebKit pagina con las fuentes de macOS.
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, msg_send, rc::Retained, sel};
use objc2_app_kit::{
    NSBackingStoreType, NSPrintInfo, NSPrintJobSavingURL, NSPrintOperation, NSPrintSaveJob,
    NSPrintingPaginationMode, NSWindow, NSWindowStyleMask,
};
use objc2_foundation::{NSDate, NSObject, NSPoint, NSRect, NSRunLoop, NSSize, NSString, NSURL};
use objc2_web_kit::{WKWebView, WKWebViewConfiguration, WKWebsiteDataStore};
use std::{
    cell::Cell,
    ffi::c_void,
    path::Path,
    time::{Duration, Instant},
};

objc2::define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "ZapdosPrintDelegate"]
    #[ivars = Cell<Option<bool>>]
    struct PrintDelegate;

    impl PrintDelegate {
        #[unsafe(method(printOperationDidRun:success:contextInfo:))]
        fn finished(&self, _op: &NSPrintOperation, ok: bool, _context: *mut c_void) {
            self.ivars().set(Some(ok));
        }
    }
);

/// `body` es el fragmento saneado por el exportador, sin recursos externos.
pub fn print_note(body: &str, path: &Path) -> Result<(), &'static str> {
    let mtm = MainThreadMarker::new().ok_or("La impresión necesita el hilo principal")?;
    let url = NSURL::from_file_path(path).ok_or("Ruta de impresión inválida")?;
    let frame = NSRect::new(NSPoint::ZERO, NSSize::new(666., 1000.));
    let html = NSString::from_str(&format!("{}{}", include_str!("note.html"), body));
    let run_loop = NSRunLoop::mainRunLoop();
    let tick = || run_loop.runUntilDate(&NSDate::dateWithTimeIntervalSinceNow(0.01));

    // SAFETY: vista privada en el hilo principal, sin JavaScript ni almacenamiento persistente.
    let view = unsafe {
        let config = WKWebViewConfiguration::new(mtm);
        config
            .defaultWebpagePreferences()
            .setAllowsContentJavaScript(false);
        config.setWebsiteDataStore(&WKWebsiteDataStore::nonPersistentDataStore(mtm));
        let view = WKWebView::initWithFrame_configuration(WKWebView::alloc(mtm), frame, &config);
        view.loadHTMLString_baseURL(&html, None)
            .ok_or("No se pudo preparar la Nota")?;
        let start = Instant::now();
        while view.isLoading() {
            if start.elapsed() > Duration::from_secs(30) {
                return Err("Se agotó el tiempo al preparar la Nota");
            }
            tick();
        }
        if view
            .title()
            .is_none_or(|title| title.to_string() != "Zapdos Notes")
        {
            return Err("No se pudo cargar la Nota para imprimir");
        }
        view
    };

    let info = NSPrintInfo::new();
    info.setPaperSize(NSSize::new(595., 842.));
    info.setTopMargin(40.);
    info.setBottomMargin(40.);
    info.setLeftMargin(48.);
    info.setRightMargin(48.);
    info.setHorizontalPagination(NSPrintingPaginationMode::Fit);
    info.setVerticalPagination(NSPrintingPaginationMode::Automatic);
    // SAFETY: la clave de guardado admite NSURL. La ventana y el delegado se conservan
    // hasta recibir el selector de finalización con la firma exigida por AppKit.
    unsafe {
        info.setJobDisposition(NSPrintSaveJob);
        info.dictionary().insert(NSPrintJobSavingURL, &*url);
        let op = view.printOperationWithPrintInfo(&info);
        op.setShowsPrintPanel(false);
        op.setShowsProgressPanel(false);
        op.setCanSpawnSeparateThread(true);
        let window = NSWindow::initWithContentRect_styleMask_backing_defer(
            NSWindow::alloc(mtm),
            frame,
            NSWindowStyleMask::Borderless,
            NSBackingStoreType::Buffered,
            false,
        );
        let delegate = PrintDelegate::alloc(mtm).set_ivars(Cell::new(None));
        let delegate: Retained<PrintDelegate> = msg_send![super(delegate), init];
        // WebKit necesita procesar eventos mientras AppKit pagina.
        op.runOperationModalForWindow_delegate_didRunSelector_contextInfo(
            &window,
            Some(&delegate),
            Some(sel!(printOperationDidRun:success:contextInfo:)),
            std::ptr::null_mut(),
        );
        loop {
            if let Some(ok) = delegate.ivars().get() {
                return ok.then_some(()).ok_or("No se pudo imprimir la Nota");
            }
            tick();
        }
    }
}
