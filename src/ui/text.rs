//! Visible text. A future translation replaces this module.

use wintrace::domain::{ErrorKind, EventSummary, EventTime, TraceError};

pub(super) const CHANNEL: &str = "Canal";
pub(super) const CHANNEL_SEARCH: &str = "Buscar canal";
pub(super) const ALL_CHANNELS_HINT: &str = "Todos los canales con eventos que tu cuenta puede leer";
pub(super) const TOGGLE_CHANNEL: &str = "Añadir o quitar de la selección";
pub(super) const INCLUDE_EMPTY: &str = "Mostrar canales vacíos";
pub(super) const LOADING_CHANNELS: &str = "Buscando canales…";
pub(super) const EMPTY_CATALOG: &str = "Sin coincidencias";
pub(super) const EVENT_ID: &str = "ID";
pub(super) const ALL: &str = "Todos";
pub(super) const SEVERITY: &str = "Nivel";
pub(super) const APPLY: &str = "Aplicar";
pub(super) const REFRESH: &str = "Actualizar";
pub(super) const CLEAR: &str = "Limpiar";
pub(super) const INVALID_ID: &str = "Introduce un ID entre 0 y 65535.";
pub(super) const INVALID_TIME: &str = "Introduce la fecha como AAAA-MM-DD o AAAA-MM-DD hh:mm.";
pub(super) const COMPUTER: &str = "Equipo";
pub(super) const FROM: &str = "Desde (UTC)";
pub(super) const UNTIL: &str = "Hasta (UTC)";
pub(super) const TIME_HINT: &str = "AAAA-MM-DD hh:mm";
pub(super) const EXACT_NAME: &str = "Nombre completo";
pub(super) const SEARCH_HINT: &str = "Buscar en los mensajes";
pub(super) const SEARCH_HELP: &str =
    "Varias palabras, \"frase exacta\" o prefijo*. Pulsa Ctrl+F para escribir aquí.";
pub(super) const RECENT: &str = "Más recientes";
pub(super) const OLDER: &str = "Más antiguos";
pub(super) const BACK: &str = "Volver";
pub(super) const BACK_HINT: &str = "Recupera la consulta anterior";
pub(super) const CANCEL: &str = "Cancelar";
pub(super) const LOADING: &str = "Cargando…";
pub(super) const CANCELLED: &str = "Consulta cancelada";
pub(super) const NO_EVENTS: &str = "No hay eventos que coincidan";
pub(super) const UTC: &str = "Fecha y hora (UTC)";
pub(super) const PROVIDER: &str = "Proveedor";
pub(super) const RECORD: &str = "Registro";
pub(super) const SELECT_EVENT: &str = "Selecciona un evento para ver sus detalles.";
pub(super) const MESSAGE: &str = "Mensaje";
pub(super) const XML: &str = "XML";
pub(super) const COPY: &str = "Copiar";
pub(super) const MESSAGE_UNAVAILABLE: &str =
    "No se pudo obtener el mensaje. Puedes consultar el XML del evento.";
pub(super) const XML_UNAVAILABLE: &str = "No se pudo obtener el XML del evento.";
pub(super) const MISSING: &str = "—";
pub(super) const FILTER_ID: &str = "Filtrar por este ID";
pub(super) const FILTER_LEVEL: &str = "Filtrar por este nivel";
pub(super) const FILTER_PROVIDER: &str = "Filtrar por este proveedor";
pub(super) const FILTER_COMPUTER: &str = "Filtrar por este equipo";
pub(super) const NEARBY: &str = "Eventos cercanos";
pub(super) const NEARBY_HINT: &str =
    "Muestra lo que ocurrió alrededor de este evento en todos los canales";

pub(super) const LIVE: &str = "En directo";
pub(super) const LIVE_HINT: &str = "Añade los eventos nuevos que cumplen los filtros";
pub(super) const GROUP: &str = "Agrupar";
pub(super) const GROUP_HINT: &str = "Reúne los eventos repetidos. Pulsa un grupo para verlos todos";
pub(super) const GROUP_ORDER_HINT: &str = "Pulsa Veces o Último para ordenar";
pub(super) const GROUPS_LIMITED: &str =
    "Hay demasiados grupos distintos. El total incluye también los que no se muestran.";
pub(super) const OCCURRENCES: &str = "Veces";
pub(super) const FIRST_SEEN: &str = "Primero (UTC)";
pub(super) const LAST_SEEN: &str = "Último (UTC)";
pub(super) const COUNTING: &str = "Contando coincidencias…";
pub(super) const PARTIAL: &str = "El recuento no ha llegado al final. Hay al menos estos eventos.";
pub(super) const LEVEL_HINT: &str = "Pulsa para filtrar por este nivel o quitar el filtro";

pub(super) const INDEXES: &str = "Índices";
pub(super) const INDEX_SCOPE: &str = "La búsqueda en mensajes usa un índice por canal en tu perfil de Windows. Guarda las palabras de los mensajes y las propiedades de los eventos.";
pub(super) const INDEX_SECURITY: &str =
    "Security y otros canales con acceso restringido no se indexan para no rebajar su protección.";
pub(super) const INDEX_NEEDED: &str = "Los canales seleccionados todavía no tienen índice.";
pub(super) const INDEX_RESTRICTED: &str = "Los canales restantes no admiten índice.";
pub(super) const STATE: &str = "Estado";
pub(super) const EVENTS: &str = "Eventos";
pub(super) const SIZE: &str = "Tamaño";
pub(super) const SYNCING: &str = "Actualizando…";
pub(super) const UP_TO_DATE: &str = "Al día";
pub(super) const PAUSED: &str = "En pausa";
pub(super) const PAUSE: &str = "Pausar";
pub(super) const RESUME: &str = "Reanudar";
pub(super) const REMOVE: &str = "Eliminar";
pub(super) const REMOVE_ALL: &str = "Eliminar todos";
pub(super) const CONFIRM_REMOVE_ALL: &str = "Confirmar eliminación";

pub(super) const LEVELS: [(u8, &str); 6] = [
    (0, "0 · Siempre"),
    (1, "1 · Crítico"),
    (2, "2 · Error"),
    (3, "3 · Advertencia"),
    (4, "4 · Información"),
    (5, "5 · Detallado"),
];

pub(super) fn level(value: Option<u8>) -> String {
    match value {
        None => MISSING.into(),
        Some(code) => LEVELS
            .iter()
            .find(|(level, _)| *level == code)
            .map_or_else(|| code.to_string(), |(_, label)| (*label).into()),
    }
}

pub(super) fn filter_level(value: Option<u8>) -> String {
    value.map_or_else(|| ALL.into(), |code| level(Some(code)))
}

/// Groups digits as Spanish typography does, with a narrow space from five digits.
pub(super) fn number(value: u64) -> String {
    let digits = value.to_string();
    if digits.len() < 5 {
        return digits;
    }
    let mut grouped = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            grouped.push('\u{a0}');
        }
        grouped.push(digit);
    }
    grouped
}

pub(super) fn bytes(value: u64) -> String {
    match value {
        0..1_048_576 => format!("{} KB", value.div_ceil(1024)),
        _ => format!("{:.1} MB", value as f64 / 1_048_576.0).replace('.', ","),
    }
}

fn plural<'a>(count: usize, one: &'a str, many: &'a str) -> &'a str {
    if count == 1 { one } else { many }
}

pub(super) fn channel_count(count: usize) -> String {
    format!("{count} {}", plural(count, "canal", "canales"))
}

/// Omits the prefix that most channels and providers share, which hides the rest in narrow columns.
pub(super) fn short_name(name: &str) -> &str {
    name.strip_prefix("Microsoft-Windows-").unwrap_or(name)
}

pub(super) fn all_channels(count: usize) -> String {
    match count {
        0 => "Todos los canales".into(),
        _ => format!("Todos los canales ({count})"),
    }
}

pub(super) fn page(page: usize, rows: usize) -> String {
    format!(
        "Página {page} · {rows} {}",
        plural(rows, "evento", "eventos")
    )
}

pub(super) fn filters(active: usize) -> String {
    match active {
        0 => "Filtros".into(),
        _ => format!("Filtros ({active})"),
    }
}

pub(super) fn unreadable(count: usize) -> String {
    format!("{} sin acceso", channel_count(count))
}

pub(super) fn plus_minus(minutes: u64) -> String {
    format!("±{minutes} min")
}

pub(super) fn nearby(minutes: u64) -> String {
    format!("{NEARBY} ({})", plus_minus(minutes))
}

pub(super) fn total(count: u64, partial: bool) -> String {
    let label = if count == 1 { "evento" } else { "eventos" };
    let least = if partial { "≥ " } else { "" };
    format!("{least}{} {label}", number(count))
}

/// Interval of the timeline with its events by severity.
pub(super) fn interval(start: EventTime, end: EventTime, counts: [u64; 3]) -> String {
    let [errors, warnings, others] = counts.map(number);
    format!(
        "{start} – {end}\n{errors} errores · {warnings} advertencias · {others} restantes\nPulsa o arrastra para ver este intervalo"
    )
}

pub(super) fn live_received(count: u64) -> String {
    format!("{LIVE} · {} recibidos", number(count))
}

pub(super) fn live_paused(count: usize) -> String {
    format!("{PAUSED} · {} en espera", number(count as u64))
}

pub(super) fn unseen(count: usize) -> String {
    format!("Ver {count} {}", plural(count, "nuevo", "nuevos"))
}

pub(super) fn unsubscribed(count: usize) -> String {
    format!("{} sin directo", channel_count(count))
}

pub(super) fn search_coverage(searched: usize, total: usize) -> String {
    format!("Se busca en {searched} de {}.", channel_count(total))
}

pub(super) fn indexes_syncing(count: usize) -> String {
    format!(
        "Actualizando {count} {}",
        plural(count, "índice", "índices")
    )
}

pub(super) fn enable_indexes(count: usize) -> String {
    match count {
        0 => "Indexar la selección".into(),
        _ => format!("Indexar {}", channel_count(count)),
    }
}

pub(super) fn index_total(count: usize, size: u64) -> String {
    format!(
        "{count} {} · {}",
        plural(count, "índice", "índices"),
        bytes(size)
    )
}

pub(super) fn selected_event(event: &EventSummary) -> String {
    format!(
        "Evento {} · Registro {} · {} · {}",
        event.event_id, event.record_id, event.channel, event.computer
    )
}

pub(super) fn error(error: TraceError) -> String {
    let message = match error.kind {
        ErrorKind::AccessDenied => "Tu cuenta no tiene acceso a este recurso.",
        ErrorKind::ChannelNotFound => "Windows no encuentra el canal.",
        ErrorKind::InvalidQuery => "Windows no admite esta consulta en el canal.",
        ErrorKind::LogChanged => "El registro ha cambiado. Actualiza la consulta.",
        ErrorKind::Cancelled => CANCELLED,
        ErrorKind::TimedOut => "Windows agotó el tiempo de espera de la consulta.",
        ErrorKind::InvalidData => "Windows devolvió datos que no se pudieron interpretar.",
        ErrorKind::MessageUnavailable => "No se encontraron los recursos del mensaje.",
        ErrorKind::Native => "La API de eventos de Windows devolvió un error.",
        ErrorKind::InvalidSearch => "Escribe al menos una letra o un número para buscar.",
        ErrorKind::IndexForbidden => {
            "Este canal tiene acceso restringido y su índice quedaría menos protegido que el registro."
        }
        ErrorKind::NotIndexed => "El canal no tiene índice.",
        ErrorKind::Storage => "No se pudo usar el índice local. Elimínalo y vuelve a crearlo.",
        ErrorKind::StorageFull => "El índice alcanzó su límite de tamaño o el disco está lleno.",
        ErrorKind::Worker => "El proceso de lectura en segundo plano se interrumpió.",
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
    fn quantities_are_readable() {
        assert_eq!(number(9999), "9999");
        assert_eq!(number(12_345), "12\u{a0}345");
        assert_eq!(number(1_234_567), "1\u{a0}234\u{a0}567");
        assert_eq!(bytes(1), "1 KB");
        assert_eq!(bytes(5_767_168), "5,5 MB");
    }
}
