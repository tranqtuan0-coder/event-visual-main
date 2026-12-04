//! Trích xuất text kèm tọa độ từ PDF (x sang phải, y tăng lên trên như PDF gốc).

use pdf_extract::{Document, MediaBox, OutputDev, OutputError, Transform};

/// Một đoạn text liên tục trên cùng một dòng.
#[derive(Debug, Clone)]
pub struct Item {
    pub page: u32,
    pub x0: f64,
    pub x1: f64,
    pub y: f64,
    pub size: f64,
    pub text: String,
}

#[derive(Debug, Clone)]
struct Ch {
    page: u32,
    x: f64,
    end: f64,
    y: f64,
    size: f64,
    text: String,
}

#[derive(Default)]
struct Collector {
    page: u32,
    height: f64,
    chars: Vec<Ch>,
}

impl OutputDev for Collector {
    fn begin_page(
        &mut self,
        page_num: u32,
        media_box: &MediaBox,
        _art_box: Option<(f64, f64, f64, f64)>,
    ) -> Result<(), OutputError> {
        self.page = page_num;
        self.height = media_box.ury - media_box.lly;
        Ok(())
    }
    fn end_page(&mut self) -> Result<(), OutputError> {
        Ok(())
    }
    fn output_character(
        &mut self,
        trm: &Transform,
        width: f64,
        _spacing: f64,
        font_size: f64,
        char: &str,
    ) -> Result<(), OutputError> {
        // trm.m32 là toạ độ y của PDF (đã tính cả ma trận văn bản), gốc ở dưới.
        let size = (trm.m11 * trm.m22).abs().sqrt() * font_size;
        let size = if size > 0.0 { size } else { font_size };
        let x = trm.m31;
        self.chars.push(Ch {
            page: self.page,
            x,
            end: x + width * size,
            y: trm.m32,
            size,
            text: char.to_string(),
        });
        Ok(())
    }
    fn begin_word(&mut self) -> Result<(), OutputError> {
        Ok(())
    }
    fn end_word(&mut self) -> Result<(), OutputError> {
        Ok(())
    }
    fn end_line(&mut self) -> Result<(), OutputError> {
        Ok(())
    }
}

/// Đọc PDF từ bộ nhớ và trả về các đoạn text đã sắp theo trang, từ trên xuống, trái sang phải.
pub fn extract_items(bytes: &[u8]) -> Result<Vec<Item>, String> {
    let doc = Document::load_mem(bytes).map_err(|e| format!("không đọc được PDF: {e}"))?;
    let mut c = Collector::default();
    pdf_extract::output_doc(&doc, &mut c).map_err(|e| format!("không trích xuất được text: {e}"))?;
    Ok(group(c.chars))
}

fn group(mut chars: Vec<Ch>) -> Vec<Item> {
    // Gom theo trang, rồi theo dòng (y gần nhau), rồi sắp theo x.
    chars.sort_by(|a, b| {
        a.page
            .cmp(&b.page)
            .then(b.y.partial_cmp(&a.y).unwrap_or(std::cmp::Ordering::Equal))
    });
    let mut lines: Vec<Vec<Ch>> = Vec::new();
    for ch in chars {
        match lines.last_mut() {
            Some(line)
                if line[0].page == ch.page
                    && (line[0].y - ch.y).abs() < line[0].size.max(ch.size) * 0.4 =>
            {
                line.push(ch)
            }
            _ => lines.push(vec![ch]),
        }
    }

    let mut items = Vec::new();
    for mut line in lines {
        line.sort_by(|a, b| a.x.partial_cmp(&b.x).unwrap_or(std::cmp::Ordering::Equal));
        let mut cur: Option<Item> = None;
        let mut last_end = 0.0;
        for ch in line {
            let gap = ch.x - last_end;
            let flush = match &cur {
                Some(_) => gap > ch.size * 1.6,
                None => false,
            };
            if flush {
                items.push(cur.take().unwrap());
            }
            match &mut cur {
                Some(it) => {
                    if gap > ch.size * 0.15 && !it.text.ends_with(' ') && ch.text != " " {
                        it.text.push(' ');
                    }
                    it.text.push_str(&ch.text);
                    it.x1 = ch.end.max(it.x1);
                }
                None => {
                    cur = Some(Item {
                        page: ch.page,
                        x0: ch.x,
                        x1: ch.end,
                        y: ch.y,
                        size: ch.size,
                        text: ch.text.clone(),
                    })
                }
            }
            last_end = ch.end;
        }
        if let Some(it) = cur {
            items.push(it);
        }
    }
    for it in &mut items {
        it.text = it.text.split_whitespace().collect::<Vec<_>>().join(" ");
    }
    items.retain(|i| !i.text.is_empty());
    items
}
