//! Visible text in Spanish and English.

use std::sync::atomic::{AtomicBool, Ordering};

use rustyevents::{
    domain::{ErrorKind, TraceError},
    eventlog,
};

/// Languages of the interface. Windows chooses the one of the event messages.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Language {
    Spanish,
    English,
}

static ENGLISH: AtomicBool = AtomicBool::new(false);

pub(super) fn set_language(language: Language) {
    ENGLISH.store(language == Language::English, Ordering::Relaxed);
}

fn english() -> bool {
    ENGLISH.load(Ordering::Relaxed)
}

fn pick<T>(spanish: T, english_text: T) -> T {
    if english() { english_text } else { spanish }
}

macro_rules! texts {
    ($($name:ident: $spanish:expr, $english:expr;)*) => {
        $(pub(super) fn $name() -> &'static str {
            pick($spanish, $english)
        })*
    };
}

/// Stands for a value that the event does not have.
pub(super) const MISSING: &str = "—";
pub(super) const XML: &str = "XML";

texts! {
    channel: "Registro", "Log";
    channel_search: "Buscar un registro (Ctrl+L)", "Find a log (Ctrl+L)";
    global_search: "Búsqueda global", "Global search";
    global_search_hint: "Reúne todos los registros con eventos que tu cuenta puede leer", "Gathers every log with events that your account can read";
    windows_logs: "Registros de Windows", "Windows Logs";
    application_logs: "Registros de aplicaciones y servicios", "Applications and Services Logs";
    evtx_files: "Archivos EVTX", "EVTX files";
    multiple: "Selección múltiple", "Multiple selection";
    multiple_hint: "Muestra casillas para reunir varios registros. También puedes pulsar con Ctrl.", "Shows check boxes to gather several logs. You can also click with Ctrl.";
    tree_options: "Registros que se muestran", "Logs to show";
    show_direct: "Analíticos y de depuración", "Analytic and debug";
    show_empty: "Vacíos", "Empty";
    show_hidden: "Mostrar todos", "Show all";
    expand_all: "Expandir todo", "Expand all";
    collapse_all: "Contraer todo", "Collapse all";
    open_log: "Ver este registro", "View this log";
    add_log: "Añadir a la selección", "Add to the selection";
    remove_log: "Quitar de la selección", "Remove from the selection";
    copy_name: "Copiar nombre completo", "Copy full name";
    index_log: "Indexar para buscar en sus mensajes", "Index to search its messages";
    state_empty: "Vacío", "Empty";
    state_disabled: "Desactivado", "Disabled";
    state_restricted: "Sin acceso", "No access";
    state_unavailable: "No disponible", "Unavailable";
    kind_admin: "Administrativo", "Admin";
    kind_operational: "Operativo", "Operational";
    kind_analytic: "Analítico", "Analytic";
    kind_debug: "Depuración", "Debug";
    loading_channels: "Buscando registros…", "Looking for logs…";
    empty_catalog: "Ningún registro coincide", "No matching logs";
    event_id: "ID", "ID";
    all: "Todos", "All";
    severity: "Nivel", "Level";
    filter: "Filtrar", "Filter";
    apply: "Aplicar", "Apply";
    refresh: "Actualizar", "Refresh";
    clear: "Limpiar", "Clear";
    invalid_id: "Introduce un ID entre 0 y 65535.", "Enter an ID between 0 and 65535.";
    invalid_time: "Introduce la fecha como AAAA-MM-DD o AAAA-MM-DD hh:mm.", "Enter the date as YYYY-MM-DD or YYYY-MM-DD hh:mm.";
    computer: "Equipo", "Computer";
    time_hint: "AAAA-MM-DD hh:mm", "YYYY-MM-DD hh:mm";
    exact_name: "Nombre completo", "Full name";
    search_hint: "Buscar en los mensajes", "Search messages";
    search_help: "Varias palabras, \"frase exacta\" o prefijo*. Pulsa Ctrl+F para escribir aquí.", "Several words, \"exact phrase\" or prefix*. Press Ctrl+F to type here.";
    recent: "Más recientes", "Newer";
    older: "Más antiguos", "Older";
    back: "Volver", "Back";
    back_hint: "Recupera la consulta anterior", "Returns to the previous query";
    cancel: "Cancelar", "Cancel";
    close: "Cerrar", "Close";
    loading: "Cargando…", "Loading…";
    cancelled: "Consulta cancelada", "Query cancelled";
    no_events: "No hay eventos que coincidan", "No matching events";
    event_time: "Fecha y hora", "Date and time";
    provider: "Origen", "Source";
    task: "Categoría de la tarea", "Task category";
    no_task: "Ninguna", "None";
    record: "N.º de registro", "Record number";
    record_short: "N.º", "No.";
    select_event: "Selecciona un evento para ver sus detalles.", "Select an event to see its details.";
    general: "General", "General";
    details: "Detalles", "Details";
    copy: "Copiar", "Copy";
    copy_row: "Copiar fila", "Copy row";
    message_unavailable: "No se pudo obtener el mensaje. Puedes consultar el XML del evento.", "The message could not be read. You can check the XML of the event.";
    xml_unavailable: "No se pudo obtener el XML del evento.", "The XML of the event could not be read.";
    filter_id: "Filtrar por este ID", "Filter by this ID";
    filter_this_level: "Filtrar por este nivel", "Filter by this level";
    filter_provider: "Filtrar por este origen", "Filter by this source";
    filter_computer: "Filtrar por este equipo", "Filter by this computer";
    nearby_events: "Eventos cercanos", "Nearby events";
    correlation: "Correlación temporal", "Time correlation";
    find_log: "Buscar un registro", "Find a log";
    page_keys: "Re Pág · Av Pág", "PgUp · PgDn";
    select_first: "Selecciona antes un evento", "Select an event first";
    nearby_hint: "Muestra lo que ocurrió alrededor de este evento en todos los registros", "Shows what happened around this event in every log";

    open_files: "Abrir archivo EVTX…", "Open EVTX file…";
    open_files_title: "Abrir archivos de registro de eventos", "Open event log files";
    evtx_description: "Registro de eventos de Windows (*.evtx)", "Windows event log (*.evtx)";
    close_file: "Quitar de la lista. El archivo no se borra.", "Remove from the list. The file is not deleted.";
    file_search_hint: "La búsqueda lee los mensajes del archivo uno por uno y puede tardar.", "The search reads the messages of the file one by one and can take a while.";

    open: "Abrir", "Open";
    export: "Exportar", "Export";
    export_title: "Exportar eventos", "Export events";
    export_name: "eventos", "events";
    csv_description: "Valores separados por comas (*.csv)", "Comma-separated values (*.csv)";
    json_description: "JSON (*.json)", "JSON (*.json)";
    export_all_csv: "Todos los resultados a CSV…", "All results to CSV…";
    export_all_json: "Todos los resultados a JSON…", "All results to JSON…";
    export_selection_hint: "Usa Ctrl o Mayús al pulsar filas para seleccionar varias", "Hold Ctrl or Shift while clicking rows to select several";

    options: "Opciones", "Options";
    analysis: "Análisis", "Analysis";
    statistics: "Estadísticas", "Statistics";
    statistics_hint: "Muestra los eventos por nivel y su distribución en el tiempo", "Shows the events by level and their distribution over time";
    theme: "Tema", "Theme";
    theme_dark: "Oscuro", "Dark";
    theme_light: "Claro", "Light";
    shortcuts: "Atajos de teclado", "Keyboard shortcuts";
    shortcut_detail_tabs: "Pestañas del detalle", "Detail tabs";
    shortcut_pages: "Página anterior o siguiente", "Previous or next page";
    shortcut_rows: "Recorrer eventos o el árbol", "Move through events or the tree";
    language: "Idioma", "Language";
    time_zone: "Fechas y horas", "Dates and times";
    local_time: "Hora local", "Local time";
    language_automatic: "El de Windows", "Same as Windows";
    automatic_summary: "Calcular siempre las estadísticas", "Always calculate the statistics";
    automatic_summary_hint: "Lee todos los eventos de cada consulta, lo que usa el procesador unos segundos en registros grandes", "Reads every event of each query, which uses the processor for a few seconds in large logs";
    preferences_not_saved: "Abierto como administrador. Los cambios de esta sesión no se guardan.", "Running as administrator. Changes in this session are not saved.";
    calculate_summary: "Calcular estadísticas", "Calculate statistics";
    calculate_summary_hint: "Cuenta todos los eventos por nivel, tiempo y grupo", "Counts every event by level, time and group";

    live: "En directo", "Live";
    live_hint: "Añade los eventos nuevos que cumplen los filtros", "Adds the new events that match the filters";
    group: "Agrupar eventos repetidos", "Group repeated events";
    group_hint: "Reúne los eventos repetidos. Pulsa un grupo para verlos todos", "Gathers repeated events. Click a group to see all of them";
    group_order_hint: "Pulsa Veces o Último para ordenar", "Click Count or Last to sort";
    groups_limited: "Hay demasiados grupos distintos. El total incluye también los que no se muestran.", "There are too many different groups. The total also includes the ones not shown.";
    occurrences: "Veces", "Count";
    counting: "Contando coincidencias…", "Counting matches…";
    partial: "El recuento no ha llegado al final. Hay al menos estos eventos.", "The count did not reach the end. There are at least this many events.";
    level_hint: "Pulsa para filtrar por este nivel o quitar el filtro", "Click to filter by this level or remove the filter";

    indexes: "Índices de búsqueda", "Search indexes";
    index_scope: "La búsqueda en mensajes usa un índice por registro en tu perfil de Windows. Guarda las palabras de los mensajes y las propiedades de los eventos.", "Searching messages uses one index per log in your Windows profile. It stores the words of the messages and the properties of the events.";
    index_security: "Seguridad y otros registros con acceso restringido no se indexan para no rebajar su protección.", "Security and other restricted logs are not indexed, so that their protection is not weakened.";
    index_elevated: "Los índices no están disponibles al ejecutar RustyEvents como administrador. Ábrelo sin elevación para buscar en los mensajes.", "Indexes are not available while RustyEvents runs as administrator. Open it without elevation to search messages.";
    index_needed: "Los registros seleccionados todavía no tienen índice.", "The selected logs have no index yet.";
    index_restricted: "Los registros restantes no admiten índice.", "The remaining logs cannot be indexed.";
    state: "Estado", "State";
    events: "Eventos", "Events";
    size: "Tamaño", "Size";
    syncing: "Actualizando…", "Updating…";
    up_to_date: "Al día", "Up to date";
    paused: "En pausa", "Paused";
    pause: "Pausar", "Pause";
    resume: "Reanudar", "Resume";
    remove: "Eliminar", "Delete";
    remove_all: "Eliminar todos", "Delete all";
    confirm_remove_all: "Confirmar eliminación", "Confirm deletion";
}

/// Levels that Windows defines.
pub(super) const LEVELS: std::ops::RangeInclusive<u8> = 0..=5;

pub(super) fn level(value: Option<u8>) -> String {
    let Some(code) = value else {
        return MISSING.into();
    };
    match code {
        // The Windows viewer does not tell this level from the fourth. The filter does.
        0 => pick("Información (0)", "Information (0)"),
        1 => pick("Crítico", "Critical"),
        2 => "Error",
        3 => pick("Advertencia", "Warning"),
        4 => pick("Información", "Information"),
        5 => pick("Detallado", "Verbose"),
        _ => return code.to_string(),
    }
    .into()
}

/// Translates the names that most providers give to their logs.
///
/// Any other name stays as it is registered.
pub(super) fn log_name(name: &str) -> &str {
    const NAMES: [(&str, &str, &str); 25] = [
        ("Application", "Aplicación", "Application"),
        ("Security", "Seguridad", "Security"),
        ("Setup", "Instalación", "Setup"),
        ("System", "Sistema", "System"),
        ("ForwardedEvents", "Eventos reenviados", "Forwarded Events"),
        ("HardwareEvents", "Eventos de hardware", "Hardware Events"),
        (
            "Key Management Service",
            "Servicio de administración de claves",
            "Key Management Service",
        ),
        ("Operational", "Operativo", "Operational"),
        ("Admin", "Administrador", "Admin"),
        ("Analytic", "Analítico", "Analytic"),
        ("Debug", "Depuración", "Debug"),
        ("Diagnostic", "Diagnóstico", "Diagnostic"),
        ("Diagnostics", "Diagnósticos", "Diagnostics"),
        ("Performance", "Rendimiento", "Performance"),
        ("Trace", "Seguimiento", "Trace"),
        ("Audit", "Auditoría", "Audit"),
        ("Informational", "Informativo", "Informational"),
        ("Connectivity", "Conectividad", "Connectivity"),
        ("Networking", "Redes", "Networking"),
        ("Storage", "Almacenamiento", "Storage"),
        ("Verbose", "Detallado", "Verbose"),
        (
            "OperationalVerbose",
            "Operativo detallado",
            "Operational verbose",
        ),
        ("FirewallVerbose", "Firewall detallado", "Firewall verbose"),
        (
            "ConnectionSecurity",
            "Seguridad de conexión",
            "Connection security",
        ),
        (
            "ConnectionSecurityVerbose",
            "Seguridad de conexión detallada",
            "Connection security verbose",
        ),
    ];
    NAMES
        .iter()
        .find(|(known, ..)| name.eq_ignore_ascii_case(known))
        .map_or(name, |(_, spanish, english_name)| {
            pick(spanish, english_name)
        })
}

/// Name of a log or a file for a title: the log itself, and what sets it apart.
pub(super) fn source_title(name: &str) -> String {
    let short = short_name(name);
    match short.rsplit_once('/') {
        Some((owner, log)) if !eventlog::is_file(name) => format!("{owner} · {}", log_name(log)),
        _ => log_name(short).into(),
    }
}

/// Prepares a text for comparing and sorting without case or Spanish accents.
pub(super) fn fold(text: &str) -> String {
    text.chars()
        .flat_map(char::to_lowercase)
        .map(|letter| match letter {
            'á' => 'a',
            'é' => 'e',
            'í' => 'i',
            'ó' => 'o',
            'ú' | 'ü' => 'u',
            other => other,
        })
        .collect()
}

/// Shown in place of the name of a task category, as in the Windows viewer.
pub(super) fn task_number(task: u16) -> String {
    match task {
        0 => no_task().into(),
        _ => format!("({task})"),
    }
}

pub(super) fn filter_level(value: Option<u8>) -> String {
    value.map_or_else(|| all().into(), |code| level(Some(code)))
}

/// Groups digits: with a fixed space from five digits in Spanish, and with commas in English.
pub(super) fn number(value: u64) -> String {
    let digits = value.to_string();
    let (separator, least) = pick(('\u{a0}', 5), (',', 4));
    if digits.len() < least {
        return digits;
    }
    let mut grouped = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            grouped.push(separator);
        }
        grouped.push(digit);
    }
    grouped
}

pub(super) fn bytes(value: u64) -> String {
    match value {
        0..1_048_576 => format!("{} KB", value.div_ceil(1024)),
        _ => format!("{:.1} MB", value as f64 / 1_048_576.0).replace('.', pick(",", ".")),
    }
}

/// A quantity with the noun that agrees with it, as Spanish and English singular and plural.
fn count(value: u64, spanish: [&str; 2], english_nouns: [&str; 2]) -> String {
    let noun = pick(spanish, english_nouns)[usize::from(value != 1)];
    format!("{} {noun}", number(value))
}

pub(super) fn event_count(value: u64) -> String {
    count(value, ["evento", "eventos"], ["event", "events"])
}

pub(super) fn channel_count(value: usize) -> String {
    count(value as u64, ["registro", "registros"], ["log", "logs"])
}

/// Counts sources, which are called logs unless there is some file among them.
pub(super) fn source_count(value: usize, files: bool) -> String {
    if files {
        count(value as u64, ["origen", "orígenes"], ["source", "sources"])
    } else {
        channel_count(value)
    }
}

/// Shortens names for narrow columns: the prefix that most channels and providers
/// share hides the rest, and a file is known by its name.
pub(super) fn short_name(name: &str) -> &str {
    if eventlog::is_file(name) {
        return name.rsplit('\\').next().unwrap_or(name);
    }
    name.strip_prefix("Microsoft-Windows-").unwrap_or(name)
}

pub(super) fn global_title(channels: usize) -> String {
    match channels {
        0 => global_search().into(),
        _ => format!("{} · {}", global_search(), channel_count(channels)),
    }
}

/// Size of the catalog and part of it that the tree leaves out.
pub(super) fn catalog_total(channels: usize, hidden: usize) -> String {
    let total = channel_count(channels);
    match hidden {
        0 => total,
        _ => format!(
            "{total} · {} {}",
            number(hidden as u64),
            pick("ocultos", "hidden")
        ),
    }
}

/// Position in the results, with their total if it is known and the page does not show it.
pub(super) fn page(page: usize, rows: usize, total: Option<u64>) -> String {
    let label = pick("Página", "Page");
    let rows = rows as u64;
    match total.filter(|total| *total > rows) {
        Some(total) => format!(
            "{label} {page} · {} {} {}",
            number(rows),
            pick("de", "of"),
            event_count(total)
        ),
        None => format!("{label} {page} · {}", event_count(rows)),
    }
}

pub(super) fn filters(active: usize) -> String {
    match active {
        0 => filter().into(),
        _ => format!("{} ({active})", filter()),
    }
}

pub(super) fn unreadable(channels: usize) -> String {
    let channels = channel_count(channels);
    pick(
        format!("{channels} sin acceso"),
        format!("{channels} unavailable"),
    )
}

pub(super) fn plus_minus(minutes: u64) -> String {
    format!("±{minutes} min")
}

pub(super) fn nearby(minutes: u64) -> String {
    format!("{} ({})", nearby_events(), plus_minus(minutes))
}

pub(super) fn total(value: u64, partial: bool) -> String {
    let least = if partial { "≥ " } else { "" };
    format!("{least}{}", event_count(value))
}

/// Adds the zone of the dates to their label.
fn dated(label: &str, local: bool) -> String {
    format!("{label} ({})", if local { "local" } else { "UTC" })
}

pub(super) fn date_time(local: bool) -> String {
    dated(event_time(), local)
}

pub(super) fn from(local: bool) -> String {
    dated(pick("Desde", "From"), local)
}

pub(super) fn until(local: bool) -> String {
    dated(pick("Hasta", "Until"), local)
}

pub(super) fn first_seen(local: bool) -> String {
    dated(pick("Primero", "First"), local)
}

pub(super) fn last_seen(local: bool) -> String {
    dated(pick("Último", "Last"), local)
}

/// Interval of the timeline with its events by severity.
pub(super) fn interval(start: &str, end: &str, counts: [u64; 3]) -> String {
    let [errors, warnings, others] = counts.map(number);
    pick(
        format!(
            "{start} – {end}\n{errors} errores · {warnings} advertencias · {others} restantes\nPulsa o arrastra para ver este intervalo"
        ),
        format!(
            "{start} – {end}\n{errors} errors · {warnings} warnings · {others} others\nClick or drag to see this interval"
        ),
    )
}

pub(super) fn live_received(value: u64) -> String {
    format!(
        "{} · {} {}",
        live(),
        number(value),
        pick("recibidos", "received")
    )
}

pub(super) fn live_paused(value: usize) -> String {
    format!(
        "{} · {} {}",
        paused(),
        number(value as u64),
        pick("en espera", "waiting")
    )
}

pub(super) fn unseen(value: usize) -> String {
    let new = count(value as u64, ["nuevo", "nuevos"], ["new", "new"]);
    format!("{} {new}", pick("Ver", "Show"))
}

pub(super) fn unsubscribed(channels: usize) -> String {
    let channels = channel_count(channels);
    pick(
        format!("{channels} sin directo"),
        format!("{channels} not live"),
    )
}

pub(super) fn search_coverage(searched: usize, total: usize) -> String {
    let total = channel_count(total);
    pick(
        format!("Se busca en {searched} de {total}."),
        format!("Searching {searched} of {total}."),
    )
}

fn index_count(value: usize) -> String {
    count(value as u64, ["índice", "índices"], ["index", "indexes"])
}

pub(super) fn indexes_syncing(value: usize) -> String {
    format!(
        "{} {}",
        pick("Actualizando", "Updating"),
        index_count(value)
    )
}

pub(super) fn enable_indexes(channels: usize) -> String {
    match channels {
        0 => pick("Indexar la selección", "Index the selection").into(),
        _ => format!("{} {}", pick("Indexar", "Index"), channel_count(channels)),
    }
}

pub(super) fn index_total(value: usize, size: u64) -> String {
    format!("{} · {}", index_count(value), bytes(size))
}

pub(super) fn export_selection(events: usize, format: &str) -> String {
    let events = count(
        events as u64,
        ["evento seleccionado", "eventos seleccionados"],
        ["selected event", "selected events"],
    );
    pick(
        format!("{events} a {format}…"),
        format!("{events} to {format}…"),
    )
}

pub(super) fn exporting(events: u64) -> String {
    format!(
        "{} {}",
        pick("Exportando", "Exporting"),
        event_count(events)
    )
}

pub(super) fn exported(events: u64, failures: usize) -> String {
    let label = pick("Exportación completa", "Export complete");
    let mut text = format!("{label} · {}", event_count(events));
    if failures > 0 {
        text.push_str(&format!(" · {}", unreadable(failures)));
    }
    text
}

pub(super) fn error(error: TraceError) -> String {
    let message = match error.kind {
        ErrorKind::AccessDenied => pick(
            "Tu cuenta no tiene acceso a este recurso.",
            "Your account has no access to this resource.",
        ),
        ErrorKind::ChannelNotFound => pick(
            "Windows no encuentra el registro o el archivo.",
            "Windows cannot find the log or the file.",
        ),
        ErrorKind::InvalidQuery => pick(
            "Windows no admite esta consulta en el registro.",
            "Windows does not support this query in the log.",
        ),
        ErrorKind::LogChanged => pick(
            "El registro ha cambiado. Actualiza la consulta.",
            "The log has changed. Refresh the query.",
        ),
        ErrorKind::Cancelled => cancelled(),
        ErrorKind::TimedOut => pick(
            "Windows agotó el tiempo de espera de la consulta.",
            "The query timed out in Windows.",
        ),
        ErrorKind::InvalidData => pick(
            "Windows devolvió datos que no se pudieron interpretar.",
            "Windows returned data that could not be interpreted.",
        ),
        ErrorKind::MessageUnavailable => pick(
            "No se encontraron los recursos del mensaje.",
            "The resources of the message were not found.",
        ),
        ErrorKind::Native => pick(
            "La API de eventos de Windows devolvió un error.",
            "The Windows event API returned an error.",
        ),
        ErrorKind::InvalidSearch => pick(
            "Escribe al menos una letra o un número para buscar.",
            "Type at least one letter or number to search.",
        ),
        ErrorKind::IndexForbidden => pick(
            "Este registro tiene acceso restringido y su índice quedaría menos protegido.",
            "This log is restricted and its index would be less protected than the log.",
        ),
        ErrorKind::NotIndexed => pick("El registro no tiene índice.", "The log has no index."),
        ErrorKind::Export => pick(
            "No se pudo escribir el archivo.",
            "The file could not be written.",
        ),
        ErrorKind::Storage => pick(
            "No se pudo usar el índice local. Elimínalo y vuelve a crearlo.",
            "The local index could not be used. Delete it and create it again.",
        ),
        ErrorKind::StorageFull => pick(
            "El índice alcanzó su límite de tamaño o el disco está lleno.",
            "The index reached its size limit or the disk is full.",
        ),
        ErrorKind::Worker => pick(
            "El proceso de lectura en segundo plano se interrumpió.",
            "The background reading process was interrupted.",
        ),
    };
    match error.hresult {
        Some(status) => format!("{message} {} · 0x{:08X}", error.operation, status as u32),
        None => message.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quantities_follow_each_language() {
        assert_eq!(number(9999), "9999");
        assert_eq!(number(1_234_567), "1\u{a0}234\u{a0}567");
        assert_eq!(bytes(1), "1 KB");
        assert_eq!(bytes(5_767_168), "5,5 MB");
        assert_eq!(channel_count(1), "1 registro");
        set_language(Language::English);
        assert_eq!(number(9999), "9,999");
        assert_eq!(number(1_234_567), "1,234,567");
        assert_eq!(bytes(5_767_168), "5.5 MB");
        assert_eq!(channel_count(2), "2 logs");
        set_language(Language::Spanish);
    }

    #[test]
    fn files_and_channels_have_short_names() {
        assert_eq!(source_title("C:\\a/b\\x.evtx"), "x.evtx");
        assert_eq!(fold("Analítico"), "analitico");
        assert_eq!(short_name("C:\\logs\\old system.evtx"), "old system.evtx");
        assert_eq!(
            short_name("Microsoft-Windows-Ntfs/Operational"),
            "Ntfs/Operational"
        );
    }
}
