//! 6502 Assembly.
//!
//! Ported from Prism 1.29.0's `prism-asm6502.js`. Written by
//! `tools/prism-port/port.js`, which walks the finished grammar objects;
//! change that script and re-run it rather than editing this file.

use crate::grammar::{e, p, pa, Grammar};

pub static ASM6502: Grammar = Grammar::new(&[
    e("comment", &[p(&[r";.*"])]),
    e("directive", &[pa(&[r"\.\w+(?= )"], 0, &["property"])]),
    e("string", &[p(&[r#"(["'`])(?:\\.|(?!\1)[^\\\r\n])*\1"#])]),
    e(
        "op-code",
        &[pa(
            &[
                r"\b(?:ADC|AND|ASL|BCC|BCS|BEQ|BIT|BMI|BNE|BPL|BRK|BVC|BVS|CLC|CLD|CLI|CLV|CMP|CPX|CPY|DEC|",
                r"DEX|DEY|EOR|INC|INX|INY|JMP|JSR|LDA|LDX|LDY|LSR|NOP|ORA|PHA|PHP|PLA|PLP|ROL|ROR|RTI|RTS|",
                r"SBC|SEC|SED|SEI|STA|STX|STY|TAX|TAY|TSX|TXA|TXS|TYA|adc|and|asl|bcc|bcs|beq|bit|bmi|bne|",
                r"bpl|brk|bvc|bvs|clc|cld|cli|clv|cmp|cpx|cpy|dec|dex|dey|eor|inc|inx|iny|jmp|jsr|lda|ldx|",
                r"ldy|lsr|nop|ora|pha|php|pla|plp|rol|ror|rti|rts|sbc|sec|sed|sei|sta|stx|sty|tax|tay|tsx|",
                r"txa|txs|tya)\b",
            ],
            0,
            &["keyword"],
        )],
    ),
    e(
        "hex-number",
        &[pa(&[r"(?i)#?\$[\da-f]{1,4}\b"], 0, &["number"])],
    ),
    e("binary-number", &[pa(&[r"#?%[01]+\b"], 0, &["number"])]),
    e("decimal-number", &[pa(&[r"#?\b\d+\b"], 0, &["number"])]),
    e("register", &[pa(&[r"(?i)\b[xya]\b"], 0, &["variable"])]),
    e("punctuation", &[p(&[r"[(),:]"])]),
]);
