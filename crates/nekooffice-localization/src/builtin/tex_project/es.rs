use crate::message::{MessageId::*, RawMessage};

pub(in crate::builtin) fn entries() -> Vec<RawMessage> {
    vec![
        RawMessage::plain(HomeOpenLatexFolder, "Abrir carpeta de LaTeX…"),
        RawMessage::plain(
            TexProjectPending,
            "Esperando la selección de una carpeta de proyecto…",
        ),
        RawMessage::plain(TexProjectReading, "Leyendo la carpeta del proyecto…"),
        RawMessage::plain(TexProjectConfirmTitle, "Abrir proyecto de LaTeX"),
        RawMessage::plain(TexProjectMainLabel, "Archivo principal"),
        RawMessage::plain(TexProjectTreeLabel, "Archivos del proyecto"),
        RawMessage::plain(
            TexProjectTreeTruncated,
            "El árbol de archivos se truncó; solo se muestra una parte acotada.",
        ),
        RawMessage::plain(TexProjectConfirm, "Abrir archivo principal"),
        RawMessage::plain(
            TexProjectCancelled,
            "Se canceló la apertura del proyecto; no se añadió ninguna pestaña de proyecto.",
        ),
        RawMessage::plain(
            TexProjectPathInvalid,
            "La ruta de la carpeta seleccionada no es válida; no se abrió ninguna pestaña de proyecto.",
        ),
        RawMessage::plain(
            TexProjectStateChanged,
            "El proyecto no se abrió porque cambió el estado de la ventana; no se añadió ninguna pestaña de proyecto.",
        ),
        RawMessage::plain(
            TexProjectRootMissing,
            "La carpeta seleccionada ya no existe; no se abrió ninguna pestaña de proyecto.",
        ),
        RawMessage::plain(
            TexProjectRootNotDirectory,
            "La ruta seleccionada no es una carpeta; no se abrió ninguna pestaña de proyecto.",
        ),
        RawMessage::plain(
            TexProjectUnsafe,
            "El proyecto contiene una ruta no segura; no se siguió y no se abrió ninguna pestaña de proyecto.",
        ),
        RawMessage::plain(
            TexProjectPermission,
            "No se pudo leer la carpeta del proyecto: permiso denegado; no se abrió ninguna pestaña de proyecto.",
        ),
        RawMessage::plain(
            TexProjectUnsupported,
            "Este sistema no puede leer la carpeta del proyecto de forma segura; no se intentó ninguna alternativa y no se abrió ninguna pestaña de proyecto.",
        ),
        RawMessage::plain(
            TexProjectChanged,
            "El proyecto cambió mientras se leía; no se abrió ninguna pestaña de proyecto. Inténtalo de nuevo.",
        ),
        RawMessage::plain(
            TexProjectFailed,
            "No se pudo leer la carpeta del proyecto; no se abrió ninguna pestaña de proyecto.",
        ),
        RawMessage::plain(
            TexProjectConfigMissing,
            "Esta carpeta no tiene un archivo de proyecto nekooffice.toml; no se abrió ninguna pestaña de proyecto.",
        ),
        RawMessage::plain(
            TexProjectConfigInvalid,
            "nekooffice.toml no es válido; no se abrió ninguna pestaña de proyecto.",
        ),
        RawMessage::plain(
            TexProjectConfigUnsupported,
            "nekooffice.toml usa un esquema no compatible; no se abrió ninguna pestaña de proyecto.",
        ),
        RawMessage::plain(
            TexProjectConfigTooLarge,
            "nekooffice.toml es demasiado grande; no se abrió ninguna pestaña de proyecto.",
        ),
        RawMessage::plain(
            TexProjectMainMissing,
            "El archivo principal configurado no está en el árbol de archivos del proyecto; no se abrió ninguna pestaña de proyecto.",
        ),
        RawMessage::plain(
            TexProjectMainUnsafe,
            "El archivo principal configurado no es un archivo regular seguro dentro del proyecto; no se abrió ninguna pestaña de proyecto.",
        ),
        RawMessage::plain(TexProjectMemberReading, "Abriendo el archivo del proyecto…"),
        RawMessage::plain(
            TexProjectMemberStateChanged,
            "El archivo no se abrió porque cambió el estado de la ventana; no se añadió ninguna pestaña.",
        ),
        RawMessage::plain(
            TexProjectMemberMissing,
            "La carpeta del proyecto o el archivo ya no existe; no se añadió ninguna pestaña.",
        ),
        RawMessage::plain(
            TexProjectMemberUnsafe,
            "El archivo no es un archivo regular seguro dentro del proyecto; no se añadió ninguna pestaña.",
        ),
        RawMessage::plain(
            TexProjectMemberPermission,
            "No se pudo leer el archivo: permiso denegado; no se añadió ninguna pestaña.",
        ),
        RawMessage::plain(
            TexProjectMemberUnsupported,
            "Este sistema no puede leer el archivo del proyecto de forma segura; no se añadió ninguna pestaña.",
        ),
        RawMessage::plain(
            TexProjectMemberChanged,
            "El proyecto o el archivo cambió mientras se abría; no se añadió ninguna pestaña. Inténtalo de nuevo.",
        ),
        RawMessage::plain(
            TexProjectMemberFailed,
            "No se pudo abrir el archivo del proyecto; no se añadió ninguna pestaña.",
        ),
    ]
}
