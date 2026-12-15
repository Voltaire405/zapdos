//! Aplicaciones de macOS. La búsqueda por nombre no consulta el disco al teclear.
use objc2_app_kit::NSWorkspace;
use objc2_foundation::{NSFileManager, NSString, NSURL};
use std::path::{Path, PathBuf};
use zapdos_core::launcher::Application;

fn bundle(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("app"))
}

// También con Spotlight desactivado. No entrar en los paquetes ni seguir enlaces a carpetas.
fn collect(dir: &Path, paths: &mut Vec<PathBuf>) {
    let Ok(entries) = dir.read_dir() else { return };
    for entry in entries.flatten() {
        if entry.file_name().as_encoded_bytes().starts_with(b".") {
            continue;
        }
        let path = entry.path();
        if bundle(&path) {
            paths.push(path);
        } else if entry.file_type().is_ok_and(|t| t.is_dir()) {
            collect(&path, paths);
        }
    }
}

fn visible(path: &Path) -> bool {
    path.is_absolute()
        && bundle(path)
        && !path.ancestors().skip(1).any(bundle)
        && !path
            .components()
            .any(|c| c.as_os_str().as_encoded_bytes().starts_with(b"."))
        && (!path.starts_with("/System/Library")
            || path.starts_with("/System/Library/CoreServices/Applications")
            || path == Path::new("/System/Library/CoreServices/Finder.app"))
}

pub fn installed() -> Vec<Application> {
    objc2::rc::autoreleasepool(|_| discover())
}

fn discover() -> Vec<Application> {
    let mut paths = Vec::new();
    for root in [
        "/Applications",
        "/System/Applications",
        "/System/Library/CoreServices/Applications",
    ] {
        collect(Path::new(root), &mut paths);
    }
    paths.push("/System/Library/CoreServices/Finder.app".into());
    if let Some(home) = std::env::home_dir() {
        collect(&home.join("Applications"), &mut paths);
    }
    // Spotlight encuentra también instalaciones fuera de las carpetas habituales.
    if let Ok(output) = std::process::Command::new("/usr/bin/mdfind")
        .args(["-0", "kMDItemContentType == 'com.apple.application-bundle'"])
        .output()
        && output.status.success()
    {
        paths.extend(
            output
                .stdout
                .split(|&b| b == 0)
                .filter_map(|part| std::str::from_utf8(part).ok())
                .map(PathBuf::from),
        );
    }
    let manager = NSFileManager::defaultManager();
    let mut seen = std::collections::HashSet::new();
    let mut apps = Vec::new();
    for path in paths {
        if !visible(&path)
            || !seen.insert(path.clone())
            || !path.join("Contents/Info.plist").is_file()
        {
            continue;
        }
        let Some(name) = path.to_str() else { continue };
        let alias = path.file_stem().unwrap().to_string_lossy().into_owned();
        let display = manager
            .displayNameAtPath(&NSString::from_str(name))
            .to_string();
        let title = display.strip_suffix(".app").unwrap_or(&display).to_owned();
        apps.push(Application { title, alias, path });
    }
    apps.sort_by_cached_key(|app| app.title.to_lowercase());
    apps.dedup_by(|a, b| a.title == b.title && a.alias == b.alias);
    apps
}

/// Icono de Finder para una fila de 22 puntos en Retina.
pub fn icon(path: &Path) -> Option<Vec<u8>> {
    use objc2::AnyThread;
    use objc2_app_kit::NSBitmapImageRep;
    use objc2_foundation::{NSPoint, NSRect, NSSize};

    objc2::rc::autoreleasepool(|_| {
        let image = NSWorkspace::sharedWorkspace().iconForFile(&NSString::from_str(path.to_str()?));
        let mut rect = NSRect::new(NSPoint::ZERO, NSSize::new(44., 44.));
        // SAFETY: el rectángulo vive durante la llamada y no se pasan opciones.
        let cg = unsafe { image.CGImageForProposedRect_context_hints(&mut rect, None, None) }?;
        let bitmap = NSBitmapImageRep::initWithCGImage(NSBitmapImageRep::alloc(), &cg);
        crate::macos::bitmap_png(&bitmap)
    })
}

pub fn open(app: &Application) -> bool {
    let Some(path) = app.path.to_str() else {
        return false;
    };
    NSWorkspace::sharedWorkspace().openURL(&NSURL::fileURLWithPath(&NSString::from_str(path)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn los_iconos_de_finder_y_calculadora_son_png_distintos() {
        let finder = icon(Path::new("/System/Library/CoreServices/Finder.app")).unwrap();
        let calculator = icon(Path::new("/System/Applications/Calculator.app")).unwrap();
        assert_ne!(finder, calculator);
        for bytes in [&finder, &calculator] {
            let (width, height) = crate::macos::image_size(bytes).unwrap();
            assert!(bytes.starts_with(b"\x89PNG"));
            assert_eq!(width, height);
            assert!(width >= 22);
        }
    }

    #[test]
    fn admite_instalaciones_anidadas_pero_no_auxiliares_ni_ocultas() {
        assert!(visible(Path::new("/Applications/Suite/Editor.app")));
        assert!(visible(Path::new("/Volumes/Apps/Editor.app")));
        assert!(!visible(Path::new(
            "/Applications/Editor.app/Contents/Helper.app"
        )));
        assert!(!visible(Path::new("/Users/me/.Trash/Editor.app")));
        assert!(!visible(Path::new(
            "/System/Library/CoreServices/loginwindow.app"
        )));
    }
}
