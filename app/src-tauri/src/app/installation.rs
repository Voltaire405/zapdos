//! La versión instalada es la única que debe registrar atajos e inicio automático.
use std::path::Path;
use std::process::Command;

const BUNDLE: &str = "/Applications/Zapdos.app";
const EXECUTABLE: &str = "/Applications/Zapdos.app/Contents/MacOS/zapdos";

pub fn check_location() -> bool {
    if std::env::current_exe().is_ok_and(|path| path == Path::new(EXECUTABLE)) {
        return true;
    }
    // Antes de tomar el bloqueo de instancia. Con -n, Launch Services no reutiliza
    // esta misma copia que todavía está arrancando.
    if Path::new(EXECUTABLE).is_file()
        && Command::new("/usr/bin/open")
            .args(["-n", BUNDLE])
            .status()
            .is_ok_and(|s| s.success())
    {
        return false;
    }
    let _ = Command::new("/usr/bin/osascript")
        .args(["-e", r#"display alert "Instala Zapdos en Aplicaciones" message "Ejecuta make install desde el proyecto o copia Zapdos.app a /Applications y ábrelo desde allí." buttons {"Aceptar"}"#])
        .status();
    false
}
