//! Visible text in Spanish and English.

use std::sync::atomic::{AtomicBool, Ordering};

use wintrace::{
    domain::{ErrorKind, EventSummary, EventTime, TraceError},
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
    channel: "Canal", "Channel";
    channel_search: "Buscar canal", "Find channel";
    all_channels_hint: "Todos los canales con eventos que tu cuenta puede leer", "Every channel with events that your account can read";
    toggle_channel: "Añadir o quitar de la selección", "Add to or remove from the selection";
    include_empty: "Mostrar canales vacíos", "Show empty channels";
    loading_channels: "Buscando canales…", "Looking for channels…";
    empty_catalog: "Sin coincidencias", "No matches";
    event_id: "ID", "ID";
    all: "Todos", "All";
    severity: "Nivel", "Level";
    apply: "Aplicar", "Apply";
    refresh: "Actualizar", "Refresh";
    clear: "Limpiar", "Clear";
    invalid_id: "Introduce un ID entre 0 y 65535.", "Enter an ID between 0 and 65535.";
    invalid_time: "Introduce la fecha como AAAA-MM-DD o AAAA-MM-DD hh:mm.", "Enter the date as YYYY-MM-DD or YYYY-MM-DD hh:mm.";
    computer: "Equipo", "Computer";
    from: "Desde (UTC)", "From (UTC)";
    until: "Hasta (UTC)", "Until (UTC)";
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
    utc: "Fecha y hora (UTC)", "Date and time (UTC)";
    provider: "Proveedor", "Provider";
    record: "Registro", "Record";
    select_event: "Selecciona un evento para ver sus detalles.", "Select an event to see its details.";
    message: "Mensaje", "Message";
    copy: "Copiar", "Copy";
    message_unavailable: "No se pudo obtener el mensaje. Puedes consultar el XML del evento.", "The message could not be read. You can check the XML of the event.";
    xml_unavailable: "No se pudo obtener el XML del evento.", "The XML of the event could not be read.";
    filter_id: "Filtrar por este ID", "Filter by this ID";
    filter_this_level: "Filtrar por este nivel", "Filter by this level";
    filter_provider: "Filtrar por este proveedor", "Filter by this provider";
    filter_computer: "Filtrar por este equipo", "Filter by this computer";
    nearby_events: "Eventos cercanos", "Nearby events";
    nearby_hint: "Muestra lo que ocurrió alrededor de este evento en todos los canales", "Shows what happened around this event in every channel";

    open_files: "Abrir archivo EVTX…", "Open EVTX file…";
    open_files_title: "Abrir archivos de registro de eventos", "Open event log files";
    evtx_description: "Registro de eventos de Windows (*.evtx)", "Windows event log (*.evtx)";
    close_file: "Quitar de la lista. El archivo no se borra.", "Remove from the list. The file is not deleted.";
    file_search_hint: "La búsqueda lee los mensajes del archivo uno por uno y puede tardar.", "The search reads the messages of the file one by one and can take a while.";

    export: "Exportar", "Export";
    export_title: "Exportar eventos", "Export events";
    export_name: "eventos", "events";
    csv_description: "Valores separados por comas (*.csv)", "Comma-separated values (*.csv)";
    json_description: "JSON (*.json)", "JSON (*.json)";
    export_all_csv: "Todos los resultados a CSV…", "All results to CSV…";
    export_all_json: "Todos los resultados a JSON…", "All results to JSON…";
    export_selection_hint: "Usa Ctrl o Mayús al pulsar filas para seleccionar varias", "Hold Ctrl or Shift while clicking rows to select several";

    options: "Opciones", "Options";
    language: "Idioma", "Language";
    language_automatic: "El de Windows", "Same as Windows";
    automatic_summary: "Calcular siempre el resumen", "Always calculate the summary";
    automatic_summary_hint: "Lee todos los eventos de cada consulta, lo que usa el procesador unos segundos en canales grandes", "Reads every event of each query, which uses the processor for a few seconds in large channels";
    preferences_not_saved: "Abierto como administrador. Los cambios de esta sesión no se guardan.", "Running as administrator. Changes in this session are not saved.";
    calculate_summary: "Calcular resumen", "Calculate summary";
    calculate_summary_hint: "Cuenta todos los eventos por nivel, tiempo y grupo", "Counts every event by level, time and group";

    live: "En directo", "Live";
    live_hint: "Añade los eventos nuevos que cumplen los filtros", "Adds the new events that match the filters";
    group: "Agrupar", "Group";
    group_hint: "Reúne los eventos repetidos. Pulsa un grupo para verlos todos", "Gathers repeated events. Click a group to see all of them";
    group_order_hint: "Pulsa Veces o Último para ordenar", "Click Count or Last to sort";
    groups_limited: "Hay demasiados grupos distintos. El total incluye también los que no se muestran.", "There are too many different groups. The total also includes the ones not shown.";
    occurrences: "Veces", "Count";
    first_seen: "Primero (UTC)", "First (UTC)";
    last_seen: "Último (UTC)", "Last (UTC)";
    counting: "Contando coincidencias…", "Counting matches…";
    partial: "El recuento no ha llegado al final. Hay al menos estos eventos.", "The count did not reach the end. There are at least this many events.";
    level_hint: "Pulsa para filtrar por este nivel o quitar el filtro", "Click to filter by this level or remove the filter";

    indexes: "Índices", "Indexes";
    index_scope: "La búsqueda en mensajes usa un índice por canal en tu perfil de Windows. Guarda las palabras de los mensajes y las propiedades de los eventos.", "Searching messages uses one index per channel in your Windows profile. It stores the words of the messages and the properties of the events.";
    index_security: "Security y otros canales con acceso restringido no se indexan para no rebajar su protección.", "Security and other restricted channels are not indexed, so that their protection is not weakened.";
    index_elevated: "Los índices no están disponibles al ejecutar WinTrace como administrador. Ábrelo sin elevación para buscar en los mensajes.", "Indexes are not available while WinTrace runs as administrator. Open it without elevation to search messages.";
    index_needed: "Los canales seleccionados todavía no tienen índice.", "The selected channels have no index yet.";
    index_restricted: "Los canales restantes no admiten índice.", "The remaining channels cannot be indexed.";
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
    let name = match code {
        0 => pick("Siempre", "Always"),
        1 => pick("Crítico", "Critical"),
        2 => "Error",
        3 => pick("Advertencia", "Warning"),
        4 => pick("Información", "Information"),
        5 => pick("Detallado", "Verbose"),
        _ => return code.to_string(),
    };
    format!("{code} · {name}")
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
    count(value as u64, ["canal", "canales"], ["channel", "channels"])
}

/// Counts sources, which are called channels unless there is some file among them.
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

pub(super) fn all_channels(channels: usize) -> String {
    let label = pick("Todos los canales", "All channels");
    match channels {
        0 => label.into(),
        _ => format!("{label} ({channels})"),
    }
}

pub(super) fn page(page: usize, rows: usize) -> String {
    let label = pick("Página", "Page");
    format!("{label} {page} · {}", event_count(rows as u64))
}

pub(super) fn filters(active: usize) -> String {
    let label = pick("Filtros", "Filters");
    match active {
        0 => label.into(),
        _ => format!("{label} ({active})"),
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

/// Interval of the timeline with its events by severity.
pub(super) fn interval(start: EventTime, end: EventTime, counts: [u64; 3]) -> String {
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

pub(super) fn selected_event(event: &EventSummary) -> String {
    format!(
        "{} {} · {} {} · {} · {}",
        pick("Evento", "Event"),
        event.event_id,
        record(),
        event.record_id,
        short_name(&event.channel),
        event.computer
    )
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
            "Windows no encuentra el canal o el archivo.",
            "Windows cannot find the channel or the file.",
        ),
        ErrorKind::InvalidQuery => pick(
            "Windows no admite esta consulta en el canal.",
            "Windows does not support this query in the channel.",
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
            "Este canal tiene acceso restringido y su índice quedaría menos protegido que el registro.",
            "This channel is restricted and its index would be less protected than the log.",
        ),
        ErrorKind::NotIndexed => pick("El canal no tiene índice.", "The channel has no index."),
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
        assert_eq!(channel_count(1), "1 canal");
        set_language(Language::English);
        assert_eq!(number(9999), "9,999");
        assert_eq!(number(1_234_567), "1,234,567");
        assert_eq!(bytes(5_767_168), "5.5 MB");
        assert_eq!(channel_count(2), "2 channels");
        set_language(Language::Spanish);
    }

    #[test]
    fn files_and_channels_have_short_names() {
        assert_eq!(short_name("C:\\logs\\old system.evtx"), "old system.evtx");
        assert_eq!(
            short_name("Microsoft-Windows-Ntfs/Operational"),
            "Ntfs/Operational"
        );
    }
}
