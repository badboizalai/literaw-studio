use std::fmt::Write as _;

use super::Block;

pub fn render(blocks: &[Block]) -> String {
    let mut out = String::new();
    for block in blocks {
        match block {
            Block::Heading(level, text) => {
                let rule = if *level < 3 { "=" } else { "-" }.repeat(text.chars().count());
                let _ = write!(out, "{text}\n{rule}\n\n");
            }
            Block::Pre(text) => {
                let _ = write!(out, "{text}\n\n");
            }
        }
    }
    out
}
