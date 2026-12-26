//! Fixed Wordcraft read-only codec adapter.
//!
//! Scope is deliberately narrow: import bytes, preflight ZIP limits, detect
//! encryption, and extract a bounded plain-text body preview. No write,
//! export, decrypt, filesystem, network or process API is used.

use std::panic::{AssertUnwindSafe, catch_unwind};

use wordcraft_doc::props::VMerge;
use wordcraft_doc::styles::PartSet;
use wordcraft_doc::{Block, Blocks, CharProps, Document, InlineObject, Paragraph, Table};

use crate::format::{DocFileFormat, MAX_WRITER_FILE_BYTES};
use crate::preview::{WriterCodecError, WriterCodecPort, WriterPreview, truncate_chars};
use crate::zip_preflight;

#[derive(Clone, Copy, Debug, Default)]
pub struct WordcraftCodec;

impl WriterCodecPort for WordcraftCodec {
    fn preview(
        &self,
        format: DocFileFormat,
        bytes: &[u8],
        max_chars: usize,
    ) -> Result<WriterPreview, WriterCodecError> {
        guard(|| preview_inner(format, bytes, max_chars))
    }
}

fn guard<T>(body: impl FnOnce() -> Result<T, WriterCodecError>) -> Result<T, WriterCodecError> {
    match catch_unwind(AssertUnwindSafe(body)) {
        Ok(result) => result,
        Err(_) => Err(WriterCodecError::Unavailable),
    }
}

/// OLE/CFB compound-file signature used by password-encrypted OOXML DOCX.
/// Preflight still runs for every input; only after preflight fails for this
/// exact signature plus a DOCX format and `is_encrypted` confirms a true CFB
/// wrapper does it classify `PasswordProtected` instead of propagating the ZIP
/// error. A ZIP merely prefixed with these bytes never gets this exception.
const OLE_COMPOUND_MAGIC: [u8; 8] = [0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1];

fn preview_inner(
    format: DocFileFormat,
    bytes: &[u8],
    max_chars: usize,
) -> Result<WriterPreview, WriterCodecError> {
    if bytes.len() > MAX_WRITER_FILE_BYTES {
        return Err(WriterCodecError::TooLarge);
    }
    // Order matters: preflight runs for every input (including bytes that
    // start with the OLE signature), because ODF is_encrypted inflates the
    // manifest XML and a prefixed ZIP must not bypass declared-size limits.
    // The sole exception is a true encrypted OOXML DOCX: its CFB wrapper has
    // no ZIP EOCD, so preflight fails; only then does a DOCX carrying the OLE
    // signature and confirming `is_encrypted` classify PasswordProtected
    // without decrypting. ODT never takes this exception.
    if let Err(error) = zip_preflight::check(bytes) {
        if format == DocFileFormat::Docx
            && bytes.starts_with(&OLE_COMPOUND_MAGIC)
            && wordcraft_docx::is_encrypted(bytes)
        {
            return Err(WriterCodecError::PasswordProtected);
        }
        return Err(error);
    }
    let encrypted = match format {
        DocFileFormat::Docx => wordcraft_docx::is_encrypted(bytes),
        DocFileFormat::Odt => wordcraft_formats::odt::is_encrypted(bytes),
    };
    if encrypted {
        return Err(WriterCodecError::PasswordProtected);
    }

    let document = match format {
        DocFileFormat::Docx => wordcraft_docx::read(bytes).map_err(map_docx_error)?,
        DocFileFormat::Odt => map_odt_import(wordcraft_formats::import("odt", bytes))?,
    };
    Ok(truncate_chars(preview_body_text(&document), max_chars))
}

fn map_odt_import(result: Option<Result<Document, String>>) -> Result<Document, WriterCodecError> {
    match result {
        None => Err(WriterCodecError::Unsupported),
        Some(Err(_)) => Err(WriterCodecError::InvalidDocument),
        Some(Ok(document)) => Ok(document),
    }
}

fn map_docx_error(error: wordcraft_docx::DocxError) -> WriterCodecError {
    use wordcraft_docx::DocxError;
    match error {
        DocxError::Limit(_) => WriterCodecError::InvalidDocument,
        DocxError::PasswordRequired | DocxError::WrongPassword | DocxError::Encryption(_) => {
            WriterCodecError::PasswordProtected
        }
        DocxError::Zip(_)
        | DocxError::MissingPart(_)
        | DocxError::Xml(_)
        | DocxError::NotWord(_)
        | DocxError::NotWordXml
        | DocxError::MailMerge(_)
        | DocxError::RadioControls => WriterCodecError::InvalidDocument,
    }
}

/// Extract the body as limited plain text, omitting hidden and tracked-deleted
/// runs. This intentionally does not delegate to `Document::plain_text`, which
/// includes both.
pub(crate) fn preview_body_text(document: &Document) -> String {
    let mut output = String::new();
    blocks_text(document, &document.body, None, &mut output);
    if output.ends_with('\n') {
        output.pop();
    }
    output
}

fn blocks_text(
    document: &Document,
    blocks: &Blocks,
    table_char: Option<&CharProps>,
    output: &mut String,
) {
    for block in blocks {
        match &**block {
            Block::Para(paragraph) => {
                let (text, all_filtered) = paragraph_text(document, paragraph, table_char);
                if all_filtered {
                    continue;
                }
                output.push_str(&text);
                output.push('\n');
            }
            Block::Table(table) => table_text(document, table, output),
        }
    }
}

fn table_text(document: &Document, table: &Table, output: &mut String) {
    let style = table
        .props
        .style
        .as_deref()
        .and_then(|id| document.styles.table_style(id));
    let ncols = table.cols();
    for (row_index, row) in table.rows.iter().enumerate() {
        let mut cells = Vec::new();
        let mut column = row.first_grid();
        for cell in &row.cells {
            let span = cell.span();
            if cell.props.vmerge == VMerge::Continue {
                column = column.saturating_add(span);
                continue;
            }
            let cell_char = style.as_ref().map(|style| {
                let bands = (
                    style.parts.band_size.unwrap_or(0),
                    style.parts.col_band_size.unwrap_or(0),
                );
                let region = PartSet::of_cell(
                    &table.props.look,
                    bands,
                    (row_index, table.rows.len()),
                    (column, span, ncols),
                );
                let mut chr = CharProps::default();
                for part in region.iter() {
                    chr.overlay(&style.part(part).chr);
                }
                chr
            });
            let mut cell_text = String::new();
            blocks_text(document, &cell.blocks, cell_char.as_ref(), &mut cell_text);
            cells.push(cell_text.trim_end_matches('\n').replace('\n', " "));
            column = column.saturating_add(span);
        }
        output.push_str(&cells.join("\t"));
        output.push('\n');
    }
}

fn paragraph_text(
    document: &Document,
    paragraph: &Paragraph,
    table_char: Option<&CharProps>,
) -> (String, bool) {
    let mut output = String::with_capacity(paragraph.text.len());
    let mut runs = paragraph.run_ranges().peekable();
    let mut object_index = 0usize;
    let mut kept_any = false;

    for (byte_index, character) in paragraph.text.char_indices() {
        while runs
            .peek()
            .is_some_and(|(range, _)| range.end <= byte_index)
        {
            runs.next();
        }
        let props = runs
            .peek()
            .filter(|(range, _)| range.contains(&byte_index))
            .map(|(_, props)| *props);
        let keep = if let Some(props) = props {
            let resolved = document.styles.resolve_char_in(
                paragraph.props.style.as_deref(),
                table_char,
                props,
            );
            !resolved.hidden && resolved.del.is_none()
        } else {
            let resolved = document.styles.resolve_char_in(
                paragraph.props.style.as_deref(),
                table_char,
                &paragraph.mark,
            );
            !resolved.hidden && resolved.del.is_none()
        };
        if character == wordcraft_doc::para::OBJ {
            if keep {
                kept_any = true;
                if let Some(object) = paragraph.objects.get(object_index) {
                    output.push_str(inline_plain_text(object));
                }
            }
            object_index = object_index.saturating_add(1);
        } else if keep {
            kept_any = true;
            output.push(character);
        }
    }

    let all_filtered = !paragraph.text.is_empty() && !kept_any;
    (output, all_filtered)
}

fn inline_plain_text(object: &InlineObject) -> &str {
    object.plain_text()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn caught_panic_maps_to_unavailable() {
        assert_eq!(
            guard::<()>(|| panic!("parser boom")),
            Err(WriterCodecError::Unavailable)
        );
    }

    #[test]
    fn odt_option_split_maps_none_err_and_ok_exactly() {
        assert_eq!(map_odt_import(None), Err(WriterCodecError::Unsupported));
        assert_eq!(
            map_odt_import(Some(Err("secret parser detail".to_owned()))),
            Err(WriterCodecError::InvalidDocument)
        );
        assert!(map_odt_import(Some(Ok(Document::from_text("visible")))).is_ok());
    }
}
