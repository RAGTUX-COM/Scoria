//! HLSL.
//!
//! Ported from Prism 1.29.0's `prism-clike.js`, `prism-c.js`, `prism-hlsl.js` and
//! `prism-opencl.js`,
//! as the grammar stands once all of them have loaded. Written by
//! `tools/prism-port/port.js`, which walks the finished grammar objects;
//! change that script and re-run it rather than editing this file.

use crate::grammar::{e, p, pa, pai, pf, pi, Grammar, GR, LB};

pub static HLSL: Grammar = Grammar::new(&[
    e(
        "comment",
        &[pf(
            &[r"//(?:[^\r\n\\]|\\(?:\r\n?|\n|(?![\r\n])))*|/\*[\s\S]*?(?:\*/|$)"],
            GR,
        )],
    ),
    e(
        "char",
        &[pf(&[r"'(?:\\(?:\r\n|[\s\S])|[^'\\\r\n]){0,32}'"], GR)],
    ),
    e(
        "macro",
        &[pai(
            &[
                r"(?im)(^[\t ]*)#\s*[a-z](?:[^\r\n\\/]|/(?!\*)|/\*(?:[^*]|\*(?!/))*\*/|\\(?:\r\n|[\s\S]))*",
            ],
            LB | GR,
            &["property"],
            &HLSL_MACRO,
        )],
    ),
    e(
        "string",
        &[pf(&[r#""(?:\\(?:\r\n|[\s\S])|[^"\\\r\n])*""#], GR)],
    ),
    e(
        "class-name",
        &[
            pf(
                &[
                    r"(\b(?:enum|struct)\s+(?:__attribute__\s*\(\([\s\S]*?\)\)\s*)?)\w+|\b[a-z]\w*_t\b",
                ],
                LB,
            ),
            p(&[
                r"\b(?:AppendStructuredBuffer|BlendState|Buffer|ByteAddressBuffer|CompileShader|",
                r"ComputeShader|ConsumeStructuredBuffer|DepthStencilState|DepthStencilView|DomainShader|",
                r"GeometryShader|Hullshader|InputPatch|LineStream|OutputPatch|PixelShader|PointStream|",
                r"RWBuffer|RWByteAddressBuffer|RWStructuredBuffer|RWTexture(?:1D|1DArray|2D|2DArray|3D)|",
                r"RasterizerState|RenderTargetView|SamplerComparisonState|SamplerState|StructuredBuffer|",
                r"Texture(?:1D|1DArray|2D|2DArray|2DMS|2DMSArray|3D|Cube|CubeArray)|TriangleStream|",
                r"VertexShader)\b",
            ]),
        ],
    ),
    e(
        "keyword",
        &[
            p(&[
                r"\b(?:asm|asm_fragment|auto|break|case|catch|cbuffer|centroid|char|class|column_major|",
                r"compile|compile_fragment|const|const_cast|continue|default|delete|discard|do|dynamic_cast|",
                r"else|enum|explicit|export|extern|for|friend|fxgroup|goto|groupshared|if|in|inline|inout|",
                r"interface|line|lineadj|linear|long|matrix|mutable|namespace|new|nointerpolation|",
                r"noperspective|operator|out|packoffset|pass|pixelfragment|point|precise|private|protected|",
                r"public|register|reinterpret_cast|return|row_major|sample|sampler|shared|short|signed|",
                r"sizeof|snorm|stateblock|stateblock_state|static|static_cast|string|struct|switch|tbuffer|",
                r"technique|technique10|technique11|template|texture|this|throw|triangle|triangleadj|try|",
                r"typedef|typename|uniform|union|unorm|unsigned|using|vector|vertexfragment|virtual|void|",
                r"volatile|while)\b",
            ]),
            p(&[
                r"\b(?:bool|double|dword|float|half|int|min(?:10float|12int|16(?:float|int|uint))|",
                r"uint)(?:[1-4](?:x[1-4])?)?\b",
            ]),
        ],
    ),
    e(
        "constant",
        &[p(&[
            r"\b(?:EOF|NULL|SEEK_CUR|SEEK_END|SEEK_SET|__DATE__|__FILE__|__LINE__|__TIMESTAMP__|__TIME__|",
            r"__func__|stderr|stdin|stdout)\b",
        ])],
    ),
    e(
        "parallel-keyword",
        &[pa(
            &[r"\bcilk_(?:for|reducer|s(?:cope|pawn|ync))\b"],
            0,
            &["keyword"],
        )],
    ),
    e("function", &[p(&[r"(?i)\b[a-z_]\w*(?=\s*\()"])]),
    e(
        "number",
        &[p(&[
            r"(?:(?:\b\d+(?:\.\d*)?|\B\.\d+)(?:[eE][+-]?\d+)?|\b0x[\da-fA-F]+)[fFhHlLuU]?\b",
        ])],
    ),
    e(
        "operator",
        &[p(&[r">>=?|<<=?|->|([-+\&|:])\1|[?:\~]|[-+*/%\&|^!=<>]=?"])],
    ),
    e("punctuation", &[p(&[r"[{}\[\];(),.:]"])]),
    e("boolean", &[p(&[r"\b(?:false|true)\b"])]),
]);

pub(super) static HLSL_MACRO: Grammar = Grammar::new(&[
    e(
        "string",
        &[
            pf(&[r"^(#\s*include\s*)<[^>]+>"], LB),
            pf(&[r#""(?:\\(?:\r\n|[\s\S])|[^"\\\r\n])*""#], GR),
        ],
    ),
    e(
        "char",
        &[pf(&[r"'(?:\\(?:\r\n|[\s\S])|[^'\\\r\n]){0,32}'"], GR)],
    ),
    e(
        "comment",
        &[pf(
            &[r"//(?:[^\r\n\\]|\\(?:\r\n?|\n|(?![\r\n])))*|/\*[\s\S]*?(?:\*/|$)"],
            GR,
        )],
    ),
    e(
        "macro-name",
        &[
            pf(&[r"(?i)(^#\s*define\s+)\w+\b(?!\()"], LB),
            pa(&[r"(?i)(^#\s*define\s+)\w+\b(?=\()"], LB, &["function"]),
        ],
    ),
    e("directive", &[pa(&[r"^(#\s*)[a-z]+"], LB, &["keyword"])]),
    e("directive-hash", &[p(&[r"^#"])]),
    e("punctuation", &[p(&[r"##|\\(?=[\r\n])"])]),
    e("expression", &[pi(&[r"\S[\s\S]*"], 0, &HLSL)]),
]);
