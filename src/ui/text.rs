use wintrace::domain::{ErrorKind, TraceError};

pub(super) const CHANNELS: &str = "Canales";
pub(super) const CHANNEL_SEARCH: &str = "Buscar canal";
pub(super) const OTHER_CHANNELS: &str = "Otros canales";
pub(super) const LOADING_CHANNELS: &str = "Buscando canales…";
pub(super) const EMPTY_CATALOG: &str = "Sin coincidencias";
pub(super) const EVENT_ID: &str = "ID de evento";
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
pub(super) const SEARCH: &str = "Buscar en mensajes";
pub(super) const SEARCH_HINT: &str = "palabras, \"frase exacta\", prefijo*";
pub(super) const ENABLE_INDEX: &str = "Indexar este canal";
pub(super) const REMOVE_INDEX: &str = "Eliminar índice";
pub(super) const INDEX_SCOPE: &str = "La búsqueda en mensajes usa un índice en tu perfil de Windows. Guarda las palabras de los mensajes y las propiedades de los eventos de este canal. Puedes eliminarlo cuando quieras.";
pub(super) const INDEX_NEEDED: &str = "Este canal todavía no tiene índice.";
pub(super) const INDEX_STARTING: &str = "Preparando el índice…";
pub(super) const FILTER_ID: &str = "Filtrar por este ID";
pub(super) const FILTER_LEVEL: &str = "Filtrar por este nivel";
pub(super) const FILTER_PROVIDER: &str = "Filtrar por este proveedor";
pub(super) const FILTER_COMPUTER: &str = "Filtrar por este equipo";
pub(super) const RECENT: &str = "Más recientes";
pub(super) const OLDER: &str = "Más antiguos";
pub(super) const CANCEL: &str = "Cancelar";
pub(super) const LOADING: &str = "Cargando…";
pub(super) const CANCELLED: &str = "Consulta cancelada";
pub(super) const NO_EVENTS: &str = "No hay eventos que coincidan";
pub(super) const UTC: &str = "Fecha y hora (UTC)";
pub(super) const PROVIDER: &str = "Proveedor";
pub(super) const RECORD: &str = "Registro";
pub(super) const DETAILS: &str = "Detalles";
pub(super) const SELECT_EVENT: &str = "Selecciona un evento para ver sus detalles.";
pub(super) const MESSAGE: &str = "Mensaje";
pub(super) const XML: &str = "XML";
pub(super) const COPY: &str = "Copiar";
pub(super) const MESSAGE_UNAVAILABLE: &str =
    "No se pudo obtener el mensaje. Puedes consultar el XML del evento.";
pub(super) const XML_UNAVAILABLE: &str = "No se pudo obtener el XML del evento.";
pub(super) const MISSING: &str = "—";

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

pub(super) fn page_count(count: usize) -> String {
    format!("{count} en esta página")
}

pub(super) fn index_syncing(count: u64) -> String {
    format!("Indexando… {count} eventos")
}

pub(super) fn index_ready(count: u64) -> String {
    format!("{count} eventos indexados")
}

pub(super) fn selected_event(id: u16, record: u64) -> String {
    format!("Evento {id} · Registro {record}")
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
        ErrorKind::Storage => "No se pudo usar el índice local. Elimínalo y vuelve a crearlo.",
        ErrorKind::StorageFull => "El índice alcanzó su límite de tamaño o el disco está lleno.",
        ErrorKind::Worker => "El proceso de lectura en segundo plano se interrumpió.",
    };
    match error.hresult {
        Some(status) => format!("{message} {} · 0x{:08X}", error.operation, status as u32),
        None => message.to_owned(),
    }
}
