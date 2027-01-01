//! SAS.
//!
//! Ported from Prism 1.29.0's `prism-sas.js`. Written by
//! `tools/prism-port/port.js`, which walks the finished grammar objects;
//! change that script and re-run it rather than editing this file.

use crate::grammar::{e, p, pa, pai, pf, pi, Grammar, GR, LB};

pub static SAS: Grammar = Grammar::new(&[
    e(
        "datalines",
        &[pai(
            &[r"(?im)^([ \t]*)(?:cards|(?:data)?lines);[\s\S]+?^[ \t]*;"],
            LB,
            &["string"],
            &SAS_DATALINES,
        )],
    ),
    e(
        "proc-sql",
        &[pi(
            &[
                r"(?im)(^proc\s+(?:fed)?sql(?:\s+[\w|=]+)?;)[\s\S]+?(?=^(?:proc\s+\w+|data|quit|run);|",
                r"(?![\s\S]))",
            ],
            LB,
            &SAS_PROC_SQL,
        )],
    ),
    e(
        "proc-groovy",
        &[pi(
            &[
                r"(?im)(^proc\s+groovy(?:\s+[\w|=]+)?;)[\s\S]+?(?=^(?:proc\s+\w+|data|quit|run);|(?![\s\S]))",
            ],
            LB,
            &SAS_PROC_GROOVY,
        )],
    ),
    e(
        "proc-lua",
        &[pi(
            &[
                r"(?im)(^proc\s+lua(?:\s+[\w|=]+)?;)[\s\S]+?(?=^(?:proc\s+\w+|data|quit|run);|(?![\s\S]))",
            ],
            LB,
            &SAS_PROC_LUA,
        )],
    ),
    e(
        "proc-cas",
        &[pi(
            &[
                r"(?im)(^proc\s+cas(?:\s+[\w|=]+)?;)[\s\S]+?(?=^(?:proc\s+\w+|quit|data);|(?![\s\S]))",
            ],
            LB,
            &SAS_PROC_CAS,
        )],
    ),
    e(
        "proc-args",
        &[pi(
            &[
                r#"(?im)(^proc\s+\w+\s+)(?!\s)(?:[^;"']|(?:"(?:""|[^"])*"(?!")|'(?:''|[^'])*'(?!')))+;"#,
            ],
            LB,
            &SAS_PROC_CAS_STATEMENT_VAR_REST,
        )],
    ),
    e(
        "macro-keyword",
        &[pa(
            &[
                r"(?i)((?:^|\s|=|\())%(?:ABORT|BY|CMS|COPY|DISPLAY|DO|ELSE|END|EVAL|GLOBAL|GO|GOTO|IF|INC|",
                r"INCLUDE|INDEX|INPUT|KTRIM|LENGTH|LET|LIST|LOCAL|PUT|QKTRIM|QSCAN|QSUBSTR|QSYSFUNC|QUPCASE|",
                r"RETURN|RUN|SCAN|SUBSTR|SUPERQ|SYMDEL|SYMEXIST|SYMGLOBL|SYMLOCAL|SYSCALL|SYSEVALF|SYSEXEC|",
                r"SYSFUNC|SYSGET|SYSRPUT|THEN|TO|TSO|UNQUOTE|UNTIL|UPCASE|WHILE|WINDOW)\b",
            ],
            LB,
            &["keyword"],
        )],
    ),
    e("macro-variable", &[p(&[r"(?i)&[a-z_]\w*"])]),
    e(
        "macro-string-functions",
        &[pi(
            &[r"(?i)((?:^|\s|=))%(?:BQUOTE|NRBQUOTE|NRQUOTE|NRSTR|QUOTE|STR)\(.*?(?:[^%]\))"],
            LB,
            &SAS_MACRO_STRING_FUNCTIONS,
        )],
    ),
    e(
        "macro-declaration",
        &[pi(&[r"(?im)^%macro[^;]+(?=;)"], 0, &SAS_MACRO_DECLARATION)],
    ),
    e(
        "macro-end",
        &[pi(&[r"(?im)^%mend[^;]+(?=;)"], 0, &SAS_MACRO_END)],
    ),
    e("macro", &[pa(&[r"%_\w+(?=\()"], 0, &["keyword"])]),
    e(
        "input",
        &[pi(&[r"(?i)\binput\s[-\w\s/*.$\&]+;"], 0, &SAS_INPUT)],
    ),
    e(
        "options-args",
        &[pi(
            &[r#"(?im)(^options)[-'"|/\\<>*+=:()\w\s]*(?=;)"#],
            LB,
            &SAS_PROC_CAS_STATEMENT_VAR_REST,
        )],
    ),
    e(
        "cas-actions",
        &[pi(
            &[
                r"(?i)(^|\s)(?:action\s+)?(?:aStore|accessControl|aggregation|audio|autotune|",
                r"bayesianNetClassifier|bioMedImage|boolRule|builtins|cardinality|cdm|clustering|",
                r"conditionalRandomFields|configuration|copula|countreg|dataDiscovery|dataPreprocess|",
                r"dataSciencePilot|dataStep|decisionTree|deduplication|deepLearn|deepNeural|deepRnn|ds2|ecm|",
                r"entityRes|espCluster|explainModel|factmac|fastKnn|fcmpact|fedSql|freqTab|gVarCluster|gam|",
                r"gleam|graphSemiSupLearn|hiddenMarkovModel|hyperGroup|ica|image|iml|kernalPca|langModel|",
                r"ldaTopic|loadStreams|mbc|mixed|mlTools|modelPublishing|network|neuralNet|nmf|",
                r"nonParametricBayes|nonlinear|optNetwork|optimization|panel|pca|percentile|phreg|pls|qkb|",
                r"qlim|quantreg|recommend|regression|reinforcementLearn|robustPca|ruleMining|sampling|",
                r"sandwich|sccasl|search(?:Analytics)?|sentimentAnalysis|sequence|session(?:Prop)?|severity|",
                r"simSystem|simple|smartData|sparkEmbeddedProcess|sparseML|spatialreg|spc|",
                r"stabilityMonitoring|svDataDescription|svm|table|text(?:Filters|Frequency|Mining|Parse|",
                r"Rule(?:Develop|Score)|Topic|Util)|timeData|transpose|tsInfo|tsReconcile|uniTimeSeries|",
                r"varReduce)\.[a-z]+\b[^;]+",
            ],
            LB,
            &SAS_PROC_CAS_CAS_ACTIONS,
        )],
    ),
    e(
        "comment",
        &[
            p(&[r"/\*[\s\S]*?\*/"]),
            pf(&[r"(?m)(^[ \t]*|;\s*)\*[^;]*;"], LB),
        ],
    ),
    e("function", &[pa(&[r"%?\b\w+(?=\()"], 0, &["keyword"])]),
    e(
        "format",
        &[pi(
            &[r"(?i)\b(?:format|put)\b=?[\w'$.]+"],
            0,
            &SAS_PROC_CAS_FORMAT,
        )],
    ),
    e(
        "altformat",
        &[pi(
            &[r"(?i)\b(?:format|put)\s+[\w']+(?:\s+[$.\w]+)+(?=;)"],
            0,
            &SAS_PROC_CAS_ALTFORMAT,
        )],
    ),
    e(
        "numeric-constant",
        &[pa(
            &[r#"(?:"(?:""|[^"])*"(?!")|'(?:''|[^'])*'(?!'))[bx]"#],
            0,
            &["number"],
        )],
    ),
    e(
        "datetime",
        &[pa(
            &[r#"(?:"(?:""|[^"])*"(?!")|'(?:''|[^'])*'(?!'))(?:dt?|t)"#],
            0,
            &["number"],
        )],
    ),
    e(
        "string",
        &[pf(&[r#"(?:"(?:""|[^"])*"(?!")|'(?:''|[^'])*'(?!'))"#], GR)],
    ),
    e(
        "step",
        &[pa(
            &[r"(?i)(^|\s)(?:proc\s+\w+|data(?!=)|quit|run)\b"],
            LB,
            &["keyword"],
        )],
    ),
    e(
        "keyword",
        &[pf(
            &[
                r"(?i)((?:^|\s)=?)(?:after|analysis|and|array|barchart|barwidth|begingraph|by|call|cas|",
                r"cbarline|cfill|class(?:lev)?|close|column|computed?|contains|continue|data(?==)|define|",
                r"delete|describe|document|do\s+over|do|dol|drop|dul|else|end(?:comp|source)?|entryTitle|",
                r"eval(?:uate)?|exec(?:ute)?|exit|file(?:name)?|fill(?:attrs)?|flist|fnc|function(?:list)?|",
                r"global|goto|group(?:by)?|headline|headskip|histogram|if|infile|keep|keylabel|keyword|label|",
                r"layout|leave|legendlabel|length|libname|loadactionset|merge|midpoints|_?null_|name|noobs|",
                r"nowd|ods|options|or|otherwise|out(?:put)?|over(?:lay)?|plot|print|put|raise|ranexp|rannor|",
                r"rbreak|retain|return|select|session|sessref|set|source|statgraph|sum|summarize|table|temp|",
                r"terminate|then\s+do|then|title\d?|to|var|when|where|xaxisopts|y2axisopts|yaxisopts)\b",
            ],
            LB,
        )],
    ),
    e(
        "operator-keyword",
        &[pa(
            &[r"(?i)\b(?:eq|ge|gt|in|le|lt|ne|not)\b"],
            0,
            &["operator"],
        )],
    ),
    e(
        "number",
        &[p(&[r"(?i)\b(?:\d[\da-f]*x|\d+(?:\.\d+)?(?:e[+-]?\d+)?)\b"])],
    ),
    e(
        "operator",
        &[p(&[r"\*\*?|\|\|?|!!?|¦¦?|<[>=]?|>[<=]?|[-+/=\&]|[\~¬^]=?"])],
    ),
    e("punctuation", &[p(&[r"[$%@.(){}\[\];,\\]"])]),
]);

pub(super) static SAS_DATALINES: Grammar = Grammar::new(&[
    e("keyword", &[p(&[r"(?i)^(?:cards|(?:data)?lines)"])]),
    e("punctuation", &[p(&[r";"])]),
]);

pub(super) static SAS_PROC_SQL: Grammar = Grammar::new(&[
    e(
        "sql",
        &[pai(
            &[
                r"(?im)^[ \t]*(?:select|alter\s+table|(?:create|describe|drop)\s+(?:index|",
                r#"table(?:\s+constraints)?|view)|create\s+unique\s+index|insert\s+into|update)(?:(?:"(?:""|"#,
                r#"[^"])*"(?!")|'(?:''|[^'])*'(?!'))|[^;"'])+;"#,
            ],
            0,
            &["language-sql"],
            &super::sql::SQL,
        )],
    ),
    e(
        "global-statements",
        &[pa(
            &[
                r"(?i)((?:^|\s)=?)(?:catname|checkpoint execute_always|dm|endsas|filename|footnote|%include|",
                r"libname|%list|lock|missing|options|page|resetline|%run|sasfile|skip|sysecho|title\d?)\b",
            ],
            LB,
            &["keyword"],
        )],
    ),
    e(
        "sql-statements",
        &[pa(
            &[
                r"(?i)(^|\s)(?:disconnect\s+from|begin|commit|exec(?:ute)?|reset|rollback|validate)\b",
            ],
            LB,
            &["keyword"],
        )],
    ),
    e(
        "number",
        &[p(&[r"(?i)\b(?:\d[\da-f]*x|\d+(?:\.\d+)?(?:e[+-]?\d+)?)\b"])],
    ),
    e(
        "numeric-constant",
        &[pa(
            &[r#"(?:"(?:""|[^"])*"(?!")|'(?:''|[^'])*'(?!'))[bx]"#],
            0,
            &["number"],
        )],
    ),
    e("punctuation", &[p(&[r"[$%@.(){}\[\];,\\]"])]),
    e(
        "string",
        &[pf(&[r#"(?:"(?:""|[^"])*"(?!")|'(?:''|[^'])*'(?!'))"#], GR)],
    ),
]);

pub(super) static SAS_PROC_GROOVY: Grammar = Grammar::new(&[
    e(
        "comment",
        &[
            p(&[r"/\*[\s\S]*?\*/"]),
            pf(&[r"(?m)(^[ \t]*|;\s*)\*[^;]*;"], LB),
        ],
    ),
    e(
        "groovy",
        &[pai(
            &[
                r#"(?im)(^[ \t]*submit(?:\s+(?:load|norun|parseonly))?)(?:(?:"(?:""|[^"])*"(?!")|'(?:''|"#,
                r#"[^'])*'(?!'))|[^"'])+?(?=endsubmit;)"#,
            ],
            LB,
            &["language-groovy"],
            &super::groovy::GROOVY,
        )],
    ),
    e(
        "keyword",
        &[pf(
            &[
                r"(?i)((?:^|\s)=?)(?:after|analysis|and|array|barchart|barwidth|begingraph|by|call|cas|",
                r"cbarline|cfill|class(?:lev)?|close|column|computed?|contains|continue|data(?==)|define|",
                r"delete|describe|document|do\s+over|do|dol|drop|dul|else|end(?:comp|source)?|entryTitle|",
                r"eval(?:uate)?|exec(?:ute)?|exit|file(?:name)?|fill(?:attrs)?|flist|fnc|function(?:list)?|",
                r"global|goto|group(?:by)?|headline|headskip|histogram|if|infile|keep|keylabel|keyword|label|",
                r"layout|leave|legendlabel|length|libname|loadactionset|merge|midpoints|_?null_|name|noobs|",
                r"nowd|ods|options|or|otherwise|out(?:put)?|over(?:lay)?|plot|print|put|raise|ranexp|rannor|",
                r"rbreak|retain|return|select|session|sessref|set|source|statgraph|sum|summarize|table|temp|",
                r"terminate|then\s+do|then|title\d?|to|var|when|where|xaxisopts|y2axisopts|yaxisopts)\b",
            ],
            LB,
        )],
    ),
    e(
        "submit-statement",
        &[pa(
            &[r"(?i)(^|\s)(?:submit(?:\s+(?:load|norun|parseonly))?|endsubmit)\b"],
            LB,
            &["keyword"],
        )],
    ),
    e(
        "global-statements",
        &[pa(
            &[
                r"(?i)((?:^|\s)=?)(?:catname|checkpoint execute_always|dm|endsas|filename|footnote|%include|",
                r"libname|%list|lock|missing|options|page|resetline|%run|sasfile|skip|sysecho|title\d?)\b",
            ],
            LB,
            &["keyword"],
        )],
    ),
    e(
        "number",
        &[p(&[r"(?i)\b(?:\d[\da-f]*x|\d+(?:\.\d+)?(?:e[+-]?\d+)?)\b"])],
    ),
    e(
        "numeric-constant",
        &[pa(
            &[r#"(?:"(?:""|[^"])*"(?!")|'(?:''|[^'])*'(?!'))[bx]"#],
            0,
            &["number"],
        )],
    ),
    e("punctuation", &[p(&[r"[$%@.(){}\[\];,\\]"])]),
    e(
        "string",
        &[pf(&[r#"(?:"(?:""|[^"])*"(?!")|'(?:''|[^'])*'(?!'))"#], GR)],
    ),
]);

pub(super) static SAS_PROC_LUA: Grammar = Grammar::new(&[
    e(
        "comment",
        &[
            p(&[r"/\*[\s\S]*?\*/"]),
            pf(&[r"(?m)(^[ \t]*|;\s*)\*[^;]*;"], LB),
        ],
    ),
    e(
        "lua",
        &[pai(
            &[
                r#"(?im)(^[ \t]*submit(?:\s+(?:load|norun|parseonly))?)(?:(?:"(?:""|[^"])*"(?!")|'(?:''|"#,
                r#"[^'])*'(?!'))|[^"'])+?(?=endsubmit;)"#,
            ],
            LB,
            &["language-lua"],
            &super::lua::LUA,
        )],
    ),
    e(
        "keyword",
        &[pf(
            &[
                r"(?i)((?:^|\s)=?)(?:after|analysis|and|array|barchart|barwidth|begingraph|by|call|cas|",
                r"cbarline|cfill|class(?:lev)?|close|column|computed?|contains|continue|data(?==)|define|",
                r"delete|describe|document|do\s+over|do|dol|drop|dul|else|end(?:comp|source)?|entryTitle|",
                r"eval(?:uate)?|exec(?:ute)?|exit|file(?:name)?|fill(?:attrs)?|flist|fnc|function(?:list)?|",
                r"global|goto|group(?:by)?|headline|headskip|histogram|if|infile|keep|keylabel|keyword|label|",
                r"layout|leave|legendlabel|length|libname|loadactionset|merge|midpoints|_?null_|name|noobs|",
                r"nowd|ods|options|or|otherwise|out(?:put)?|over(?:lay)?|plot|print|put|raise|ranexp|rannor|",
                r"rbreak|retain|return|select|session|sessref|set|source|statgraph|sum|summarize|table|temp|",
                r"terminate|then\s+do|then|title\d?|to|var|when|where|xaxisopts|y2axisopts|yaxisopts)\b",
            ],
            LB,
        )],
    ),
    e(
        "submit-statement",
        &[pa(
            &[r"(?i)(^|\s)(?:submit(?:\s+(?:load|norun|parseonly))?|endsubmit)\b"],
            LB,
            &["keyword"],
        )],
    ),
    e(
        "global-statements",
        &[pa(
            &[
                r"(?i)((?:^|\s)=?)(?:catname|checkpoint execute_always|dm|endsas|filename|footnote|%include|",
                r"libname|%list|lock|missing|options|page|resetline|%run|sasfile|skip|sysecho|title\d?)\b",
            ],
            LB,
            &["keyword"],
        )],
    ),
    e(
        "number",
        &[p(&[r"(?i)\b(?:\d[\da-f]*x|\d+(?:\.\d+)?(?:e[+-]?\d+)?)\b"])],
    ),
    e(
        "numeric-constant",
        &[pa(
            &[r#"(?:"(?:""|[^"])*"(?!")|'(?:''|[^'])*'(?!'))[bx]"#],
            0,
            &["number"],
        )],
    ),
    e("punctuation", &[p(&[r"[$%@.(){}\[\];,\\]"])]),
    e(
        "string",
        &[pf(&[r#"(?:"(?:""|[^"])*"(?!")|'(?:''|[^'])*'(?!'))"#], GR)],
    ),
]);

pub(super) static SAS_PROC_CAS: Grammar = Grammar::new(&[
    e(
        "comment",
        &[
            p(&[r"/\*[\s\S]*?\*/"]),
            pf(&[r"(?m)(^[ \t]*|;\s*)\*[^;]*;"], LB),
        ],
    ),
    e(
        "statement-var",
        &[pi(
            &[r"(?im)((?:^|\s)=?)saveresult\s[^;]+"],
            LB,
            &SAS_PROC_CAS_STATEMENT_VAR,
        )],
    ),
    e(
        "cas-actions",
        &[pi(
            &[
                r"(?i)(^|\s)(?:action\s+)?(?:aStore|accessControl|aggregation|audio|autotune|",
                r"bayesianNetClassifier|bioMedImage|boolRule|builtins|cardinality|cdm|clustering|",
                r"conditionalRandomFields|configuration|copula|countreg|dataDiscovery|dataPreprocess|",
                r"dataSciencePilot|dataStep|decisionTree|deduplication|deepLearn|deepNeural|deepRnn|ds2|ecm|",
                r"entityRes|espCluster|explainModel|factmac|fastKnn|fcmpact|fedSql|freqTab|gVarCluster|gam|",
                r"gleam|graphSemiSupLearn|hiddenMarkovModel|hyperGroup|ica|image|iml|kernalPca|langModel|",
                r"ldaTopic|loadStreams|mbc|mixed|mlTools|modelPublishing|network|neuralNet|nmf|",
                r"nonParametricBayes|nonlinear|optNetwork|optimization|panel|pca|percentile|phreg|pls|qkb|",
                r"qlim|quantreg|recommend|regression|reinforcementLearn|robustPca|ruleMining|sampling|",
                r"sandwich|sccasl|search(?:Analytics)?|sentimentAnalysis|sequence|session(?:Prop)?|severity|",
                r"simSystem|simple|smartData|sparkEmbeddedProcess|sparseML|spatialreg|spc|",
                r"stabilityMonitoring|svDataDescription|svm|table|text(?:Filters|Frequency|Mining|Parse|",
                r"Rule(?:Develop|Score)|Topic|Util)|timeData|transpose|tsInfo|tsReconcile|uniTimeSeries|",
                r"varReduce)\.[a-z]+\b[^;]+",
            ],
            LB,
            &SAS_PROC_CAS_CAS_ACTIONS,
        )],
    ),
    e(
        "statement",
        &[pi(
            &[r"(?im)((?:^|\s)=?)(?:default|(?:un)?set|on|output|upload)[^;]+"],
            LB,
            &SAS_PROC_CAS_STATEMENT_VAR_REST,
        )],
    ),
    e(
        "step",
        &[pa(
            &[r"(?i)(^|\s)(?:proc\s+\w+|data(?!=)|quit|run)\b"],
            LB,
            &["keyword"],
        )],
    ),
    e(
        "keyword",
        &[pf(
            &[
                r"(?i)((?:^|\s)=?)(?:after|analysis|and|array|barchart|barwidth|begingraph|by|call|cas|",
                r"cbarline|cfill|class(?:lev)?|close|column|computed?|contains|continue|data(?==)|define|",
                r"delete|describe|document|do\s+over|do|dol|drop|dul|else|end(?:comp|source)?|entryTitle|",
                r"eval(?:uate)?|exec(?:ute)?|exit|file(?:name)?|fill(?:attrs)?|flist|fnc|function(?:list)?|",
                r"global|goto|group(?:by)?|headline|headskip|histogram|if|infile|keep|keylabel|keyword|label|",
                r"layout|leave|legendlabel|length|libname|loadactionset|merge|midpoints|_?null_|name|noobs|",
                r"nowd|ods|options|or|otherwise|out(?:put)?|over(?:lay)?|plot|print|put|raise|ranexp|rannor|",
                r"rbreak|retain|return|select|session|sessref|set|source|statgraph|sum|summarize|table|temp|",
                r"terminate|then\s+do|then|title\d?|to|var|when|where|xaxisopts|y2axisopts|yaxisopts)\b",
            ],
            LB,
        )],
    ),
    e("function", &[pa(&[r"%?\b\w+(?=\()"], 0, &["keyword"])]),
    e(
        "format",
        &[pi(
            &[r"(?i)\b(?:format|put)\b=?[\w'$.]+"],
            0,
            &SAS_PROC_CAS_FORMAT,
        )],
    ),
    e(
        "altformat",
        &[pi(
            &[r"(?i)\b(?:format|put)\s+[\w']+(?:\s+[$.\w]+)+(?=;)"],
            0,
            &SAS_PROC_CAS_ALTFORMAT,
        )],
    ),
    e(
        "global-statements",
        &[pa(
            &[
                r"(?i)((?:^|\s)=?)(?:catname|checkpoint execute_always|dm|endsas|filename|footnote|%include|",
                r"libname|%list|lock|missing|options|page|resetline|%run|sasfile|skip|sysecho|title\d?)\b",
            ],
            LB,
            &["keyword"],
        )],
    ),
    e(
        "number",
        &[p(&[r"(?i)\b(?:\d[\da-f]*x|\d+(?:\.\d+)?(?:e[+-]?\d+)?)\b"])],
    ),
    e(
        "numeric-constant",
        &[pa(
            &[r#"(?:"(?:""|[^"])*"(?!")|'(?:''|[^'])*'(?!'))[bx]"#],
            0,
            &["number"],
        )],
    ),
    e("punctuation", &[p(&[r"[$%@.(){}\[\];,\\]"])]),
    e(
        "string",
        &[pf(&[r#"(?:"(?:""|[^"])*"(?!")|'(?:''|[^'])*'(?!'))"#], GR)],
    ),
]);

pub(super) static SAS_PROC_CAS_STATEMENT_VAR: Grammar = Grammar::with_rest(
    &[e(
        "statement",
        &[pi(
            &[r"(?i)^saveresult\s+\S+"],
            0,
            &SAS_PROC_CAS_STATEMENT_VAR_STATEMENT,
        )],
    )],
    &SAS_PROC_CAS_STATEMENT_VAR_REST,
);

pub(super) static SAS_PROC_CAS_STATEMENT_VAR_REST: Grammar = Grammar::new(&[
    e("function", &[pa(&[r"%?\b\w+(?=\()"], 0, &["keyword"])]),
    e("arg-value", &[pf(&[r"(?i)(=\s*)[A-Z\.]+"], LB)]),
    e("operator", &[p(&[r"="])]),
    e("macro-variable", &[p(&[r"(?i)&[a-z_]\w*"])]),
    e("arg", &[pa(&[r"(?i)[A-Z]+"], 0, &["keyword"])]),
    e(
        "number",
        &[p(&[r"(?i)\b(?:\d[\da-f]*x|\d+(?:\.\d+)?(?:e[+-]?\d+)?)\b"])],
    ),
    e(
        "numeric-constant",
        &[pa(
            &[r#"(?:"(?:""|[^"])*"(?!")|'(?:''|[^'])*'(?!'))[bx]"#],
            0,
            &["number"],
        )],
    ),
    e("punctuation", &[p(&[r"[$%@.(){}\[\];,\\]"])]),
    e(
        "string",
        &[pf(&[r#"(?:"(?:""|[^"])*"(?!")|'(?:''|[^'])*'(?!'))"#], GR)],
    ),
]);

pub(super) static SAS_PROC_CAS_STATEMENT_VAR_STATEMENT: Grammar =
    Grammar::new(&[e("keyword", &[p(&[r"(?i)^(?:saveresult)"])])]);

pub(super) static SAS_PROC_CAS_CAS_ACTIONS: Grammar = Grammar::new(&[
    e(
        "keyword",
        &[p(&[
            r"(?i)(?:aStore|accessControl|aggregation|audio|autotune|bayesianNetClassifier|bioMedImage|",
            r"boolRule|builtins|cardinality|cdm|clustering|conditionalRandomFields|configuration|copula|",
            r"countreg|dataDiscovery|dataPreprocess|dataSciencePilot|dataStep|decisionTree|deduplication|",
            r"deepLearn|deepNeural|deepRnn|ds2|ecm|entityRes|espCluster|explainModel|factmac|fastKnn|",
            r"fcmpact|fedSql|freqTab|gVarCluster|gam|gleam|graphSemiSupLearn|hiddenMarkovModel|",
            r"hyperGroup|ica|image|iml|kernalPca|langModel|ldaTopic|loadStreams|mbc|mixed|mlTools|",
            r"modelPublishing|network|neuralNet|nmf|nonParametricBayes|nonlinear|optNetwork|optimization|",
            r"panel|pca|percentile|phreg|pls|qkb|qlim|quantreg|recommend|regression|reinforcementLearn|",
            r"robustPca|ruleMining|sampling|sandwich|sccasl|search(?:Analytics)?|sentimentAnalysis|",
            r"sequence|session(?:Prop)?|severity|simSystem|simple|smartData|sparkEmbeddedProcess|",
            r"sparseML|spatialreg|spc|stabilityMonitoring|svDataDescription|svm|table|text(?:Filters|",
            r"Frequency|Mining|Parse|Rule(?:Develop|Score)|Topic|Util)|timeData|transpose|tsInfo|",
            r"tsReconcile|uniTimeSeries|varReduce)\.[a-z]+\b",
        ])],
    ),
    e("action", &[pa(&[r"(?i)(?:action)"], 0, &["keyword"])]),
    e(
        "comment",
        &[
            p(&[r"/\*[\s\S]*?\*/"]),
            pf(&[r"(?m)(^[ \t]*|;\s*)\*[^;]*;"], LB),
        ],
    ),
    e("function", &[pa(&[r"%?\b\w+(?=\()"], 0, &["keyword"])]),
    e("arg-value", &[pf(&[r"(?i)(=\s*)[A-Z\.]+"], LB)]),
    e("operator", &[p(&[r"="])]),
    e("argument", &[pa(&[r"(?i)[A-Z]+"], 0, &["keyword"])]),
    e(
        "number",
        &[p(&[r"(?i)\b(?:\d[\da-f]*x|\d+(?:\.\d+)?(?:e[+-]?\d+)?)\b"])],
    ),
    e(
        "numeric-constant",
        &[pa(
            &[r#"(?:"(?:""|[^"])*"(?!")|'(?:''|[^'])*'(?!'))[bx]"#],
            0,
            &["number"],
        )],
    ),
    e("punctuation", &[p(&[r"[$%@.(){}\[\];,\\]"])]),
    e(
        "string",
        &[pf(&[r#"(?:"(?:""|[^"])*"(?!")|'(?:''|[^'])*'(?!'))"#], GR)],
    ),
]);

pub(super) static SAS_PROC_CAS_FORMAT: Grammar = Grammar::new(&[
    e("keyword", &[p(&[r"(?i)^(?:format|put)(?==)"])]),
    e("equals", &[p(&[r"="])]),
    e("format", &[pa(&[r"(?:\w|\$\d)+\.\d?"], 0, &["number"])]),
]);

pub(super) static SAS_PROC_CAS_ALTFORMAT: Grammar = Grammar::new(&[
    e("keyword", &[p(&[r"(?i)^(?:format|put)"])]),
    e("format", &[pa(&[r"[\w$]+\.\d?"], 0, &["number"])]),
]);

pub(super) static SAS_MACRO_STRING_FUNCTIONS: Grammar = Grammar::new(&[
    e(
        "function",
        &[pa(
            &[r"(?i)%(?:BQUOTE|NRBQUOTE|NRQUOTE|NRSTR|QUOTE|STR)"],
            0,
            &["keyword"],
        )],
    ),
    e(
        "macro-keyword",
        &[pa(
            &[
                r"(?i)((?:^|\s|=|\())%(?:ABORT|BY|CMS|COPY|DISPLAY|DO|ELSE|END|EVAL|GLOBAL|GO|GOTO|IF|INC|",
                r"INCLUDE|INDEX|INPUT|KTRIM|LENGTH|LET|LIST|LOCAL|PUT|QKTRIM|QSCAN|QSUBSTR|QSYSFUNC|QUPCASE|",
                r"RETURN|RUN|SCAN|SUBSTR|SUPERQ|SYMDEL|SYMEXIST|SYMGLOBL|SYMLOCAL|SYSCALL|SYSEVALF|SYSEXEC|",
                r"SYSFUNC|SYSGET|SYSRPUT|THEN|TO|TSO|UNQUOTE|UNTIL|UPCASE|WHILE|WINDOW)\b",
            ],
            LB,
            &["keyword"],
        )],
    ),
    e("macro-variable", &[p(&[r"(?i)&[a-z_]\w*"])]),
    e("escaped-char", &[p(&[r#"%['"()<>=¬^\~;,#]"#])]),
    e("punctuation", &[p(&[r"[$%@.(){}\[\];,\\]"])]),
]);

pub(super) static SAS_MACRO_DECLARATION: Grammar =
    Grammar::new(&[e("keyword", &[p(&[r"(?i)%macro"])])]);

pub(super) static SAS_MACRO_END: Grammar = Grammar::new(&[e("keyword", &[p(&[r"(?i)%mend"])])]);

pub(super) static SAS_INPUT: Grammar = Grammar::new(&[
    e("input", &[pa(&[r"(?i)^input"], 0, &["keyword"])]),
    e(
        "comment",
        &[
            p(&[r"/\*[\s\S]*?\*/"]),
            pf(&[r"(?m)(^[ \t]*|;\s*)\*[^;]*;"], LB),
        ],
    ),
    e(
        "number",
        &[p(&[r"(?i)\b(?:\d[\da-f]*x|\d+(?:\.\d+)?(?:e[+-]?\d+)?)\b"])],
    ),
    e(
        "numeric-constant",
        &[pa(
            &[r#"(?:"(?:""|[^"])*"(?!")|'(?:''|[^'])*'(?!'))[bx]"#],
            0,
            &["number"],
        )],
    ),
]);
