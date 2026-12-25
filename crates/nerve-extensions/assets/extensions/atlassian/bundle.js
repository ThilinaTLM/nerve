(() => {
  var __create = Object.create;
  var __defProp = Object.defineProperty;
  var __getOwnPropDesc = Object.getOwnPropertyDescriptor;
  var __getOwnPropNames = Object.getOwnPropertyNames;
  var __getProtoOf = Object.getPrototypeOf;
  var __hasOwnProp = Object.prototype.hasOwnProperty;
  var __typeError = (msg) => {
    throw TypeError(msg);
  };
  var __defNormalProp = (obj, key, value) => key in obj ? __defProp(obj, key, { enumerable: true, configurable: true, writable: true, value }) : obj[key] = value;
  var __esm = (fn, res, err) => function __init() {
    if (err) throw err[0];
    try {
      return fn && (res = (0, fn[__getOwnPropNames(fn)[0]])(fn = 0)), res;
    } catch (e) {
      throw err = [e], e;
    }
  };
  var __commonJS = (cb, mod) => function __require() {
    try {
      return mod || (0, cb[__getOwnPropNames(cb)[0]])((mod = { exports: {} }).exports, mod), mod.exports;
    } catch (e) {
      throw mod = 0, e;
    }
  };
  var __export = (target2, all) => {
    for (var name in all)
      __defProp(target2, name, { get: all[name], enumerable: true });
  };
  var __copyProps = (to, from, except, desc) => {
    if (from && typeof from === "object" || typeof from === "function") {
      for (let key of __getOwnPropNames(from))
        if (!__hasOwnProp.call(to, key) && key !== except)
          __defProp(to, key, { get: () => from[key], enumerable: !(desc = __getOwnPropDesc(from, key)) || desc.enumerable });
    }
    return to;
  };
  var __toESM = (mod, isNodeMode, target2) => (target2 = mod != null ? __create(__getProtoOf(mod)) : {}, __copyProps(
    // If the importer is in node compatibility mode or this is not an ESM
    // file that has been converted to a CommonJS file using a Babel-
    // compatible transform (i.e. "__esModule" has not been set), then set
    // "default" to the CommonJS "module.exports" for node compatibility.
    isNodeMode || !mod || !mod.__esModule ? __defProp(target2, "default", { value: mod, enumerable: true }) : target2,
    mod
  ));
  var __toCommonJS = (mod) => __copyProps(__defProp({}, "__esModule", { value: true }), mod);
  var __publicField = (obj, key, value) => __defNormalProp(obj, typeof key !== "symbol" ? key + "" : key, value);
  var __accessCheck = (obj, member, msg) => member.has(obj) || __typeError("Cannot " + msg);
  var __privateGet = (obj, member, getter) => (__accessCheck(obj, member, "read from private field"), getter ? getter.call(obj) : member.get(obj));
  var __privateAdd = (obj, member, value) => member.has(obj) ? __typeError("Cannot add the same private member more than once") : member instanceof WeakSet ? member.add(obj) : member.set(obj, value);
  var __privateSet = (obj, member, value, setter) => (__accessCheck(obj, member, "write to private field"), setter ? setter.call(obj, value) : member.set(obj, value), value);

  // nerve:extension-api
  var require_extension_api = __commonJS({
    "nerve:extension-api"(exports, module) {
      module.exports = globalThis.__nerveExtensionApi;
    }
  });

  // node_modules/.pnpm/node-html-markdown@2.0.0/node_modules/node-html-markdown/dist/translator.js
  var require_translator = __commonJS({
    "node_modules/.pnpm/node-html-markdown@2.0.0/node_modules/node-html-markdown/dist/translator.js"(exports) {
      "use strict";
      Object.defineProperty(exports, "__esModule", { value: true });
      exports.isTranslatorConfig = exports.TranslatorCollection = exports.PostProcessResult = void 0;
      exports.createTranslatorContext = createTranslatorContext;
      var PostProcessResult;
      (function(PostProcessResult2) {
        PostProcessResult2[PostProcessResult2["NoChange"] = 0] = "NoChange";
        PostProcessResult2[PostProcessResult2["RemoveNode"] = 1] = "RemoveNode";
      })(PostProcessResult || (exports.PostProcessResult = PostProcessResult = {}));
      var TranslatorCollection = class {
        get size() {
          return Object.keys(this).length;
        }
        /**
         * Add / update translator config for one or more element tags
         */
        set(keys, config, preserveBase) {
          keys.split(",").forEach((el) => {
            el = el.toUpperCase();
            let res = config;
            if (preserveBase) {
              const base = this[el];
              if ((0, exports.isTranslatorConfig)(base))
                res = !(0, exports.isTranslatorConfig)(config) ? Object.assign((...args) => config.apply(void 0, args), { base }) : Object.assign(Object.assign({}, base), config);
            }
            this[el] = res;
          });
        }
        /**
         * Get translator config for element tag
         */
        get(key) {
          return this[key.toUpperCase()];
        }
        /**
         * Returns array of entries
         */
        entries() {
          return Object.entries(this);
        }
        /**
         * Remove translator config for one or more element tags
         */
        remove(keys) {
          keys.split(",").forEach((el) => delete this[el.toUpperCase()]);
        }
      };
      exports.TranslatorCollection = TranslatorCollection;
      var isTranslatorConfig = (v) => typeof v === "object";
      exports.isTranslatorConfig = isTranslatorConfig;
      function createTranslatorContext(visitor, node, metadata, base) {
        const { instance, nodeMetadata } = visitor;
        return Object.assign({
          node,
          options: instance.options,
          parent: node.parentNode,
          nodeMetadata,
          visitor,
          base
        }, metadata);
      }
    }
  });

  // node_modules/.pnpm/he@1.2.0/node_modules/he/he.js
  var require_he = __commonJS({
    "node_modules/.pnpm/he@1.2.0/node_modules/he/he.js"(exports, module) {
      (function(root) {
        var freeExports = typeof exports == "object" && exports;
        var freeModule = typeof module == "object" && module && module.exports == freeExports && module;
        var freeGlobal = typeof global == "object" && global;
        if (freeGlobal.global === freeGlobal || freeGlobal.window === freeGlobal) {
          root = freeGlobal;
        }
        var regexAstralSymbols = /[\uD800-\uDBFF][\uDC00-\uDFFF]/g;
        var regexAsciiWhitelist = /[\x01-\x7F]/g;
        var regexBmpWhitelist = /[\x01-\t\x0B\f\x0E-\x1F\x7F\x81\x8D\x8F\x90\x9D\xA0-\uFFFF]/g;
        var regexEncodeNonAscii = /<\u20D2|=\u20E5|>\u20D2|\u205F\u200A|\u219D\u0338|\u2202\u0338|\u2220\u20D2|\u2229\uFE00|\u222A\uFE00|\u223C\u20D2|\u223D\u0331|\u223E\u0333|\u2242\u0338|\u224B\u0338|\u224D\u20D2|\u224E\u0338|\u224F\u0338|\u2250\u0338|\u2261\u20E5|\u2264\u20D2|\u2265\u20D2|\u2266\u0338|\u2267\u0338|\u2268\uFE00|\u2269\uFE00|\u226A\u0338|\u226A\u20D2|\u226B\u0338|\u226B\u20D2|\u227F\u0338|\u2282\u20D2|\u2283\u20D2|\u228A\uFE00|\u228B\uFE00|\u228F\u0338|\u2290\u0338|\u2293\uFE00|\u2294\uFE00|\u22B4\u20D2|\u22B5\u20D2|\u22D8\u0338|\u22D9\u0338|\u22DA\uFE00|\u22DB\uFE00|\u22F5\u0338|\u22F9\u0338|\u2933\u0338|\u29CF\u0338|\u29D0\u0338|\u2A6D\u0338|\u2A70\u0338|\u2A7D\u0338|\u2A7E\u0338|\u2AA1\u0338|\u2AA2\u0338|\u2AAC\uFE00|\u2AAD\uFE00|\u2AAF\u0338|\u2AB0\u0338|\u2AC5\u0338|\u2AC6\u0338|\u2ACB\uFE00|\u2ACC\uFE00|\u2AFD\u20E5|[\xA0-\u0113\u0116-\u0122\u0124-\u012B\u012E-\u014D\u0150-\u017E\u0192\u01B5\u01F5\u0237\u02C6\u02C7\u02D8-\u02DD\u0311\u0391-\u03A1\u03A3-\u03A9\u03B1-\u03C9\u03D1\u03D2\u03D5\u03D6\u03DC\u03DD\u03F0\u03F1\u03F5\u03F6\u0401-\u040C\u040E-\u044F\u0451-\u045C\u045E\u045F\u2002-\u2005\u2007-\u2010\u2013-\u2016\u2018-\u201A\u201C-\u201E\u2020-\u2022\u2025\u2026\u2030-\u2035\u2039\u203A\u203E\u2041\u2043\u2044\u204F\u2057\u205F-\u2063\u20AC\u20DB\u20DC\u2102\u2105\u210A-\u2113\u2115-\u211E\u2122\u2124\u2127-\u2129\u212C\u212D\u212F-\u2131\u2133-\u2138\u2145-\u2148\u2153-\u215E\u2190-\u219B\u219D-\u21A7\u21A9-\u21AE\u21B0-\u21B3\u21B5-\u21B7\u21BA-\u21DB\u21DD\u21E4\u21E5\u21F5\u21FD-\u2205\u2207-\u2209\u220B\u220C\u220F-\u2214\u2216-\u2218\u221A\u221D-\u2238\u223A-\u2257\u2259\u225A\u225C\u225F-\u2262\u2264-\u228B\u228D-\u229B\u229D-\u22A5\u22A7-\u22B0\u22B2-\u22BB\u22BD-\u22DB\u22DE-\u22E3\u22E6-\u22F7\u22F9-\u22FE\u2305\u2306\u2308-\u2310\u2312\u2313\u2315\u2316\u231C-\u231F\u2322\u2323\u232D\u232E\u2336\u233D\u233F\u237C\u23B0\u23B1\u23B4-\u23B6\u23DC-\u23DF\u23E2\u23E7\u2423\u24C8\u2500\u2502\u250C\u2510\u2514\u2518\u251C\u2524\u252C\u2534\u253C\u2550-\u256C\u2580\u2584\u2588\u2591-\u2593\u25A1\u25AA\u25AB\u25AD\u25AE\u25B1\u25B3-\u25B5\u25B8\u25B9\u25BD-\u25BF\u25C2\u25C3\u25CA\u25CB\u25EC\u25EF\u25F8-\u25FC\u2605\u2606\u260E\u2640\u2642\u2660\u2663\u2665\u2666\u266A\u266D-\u266F\u2713\u2717\u2720\u2736\u2758\u2772\u2773\u27C8\u27C9\u27E6-\u27ED\u27F5-\u27FA\u27FC\u27FF\u2902-\u2905\u290C-\u2913\u2916\u2919-\u2920\u2923-\u292A\u2933\u2935-\u2939\u293C\u293D\u2945\u2948-\u294B\u294E-\u2976\u2978\u2979\u297B-\u297F\u2985\u2986\u298B-\u2996\u299A\u299C\u299D\u29A4-\u29B7\u29B9\u29BB\u29BC\u29BE-\u29C5\u29C9\u29CD-\u29D0\u29DC-\u29DE\u29E3-\u29E5\u29EB\u29F4\u29F6\u2A00-\u2A02\u2A04\u2A06\u2A0C\u2A0D\u2A10-\u2A17\u2A22-\u2A27\u2A29\u2A2A\u2A2D-\u2A31\u2A33-\u2A3C\u2A3F\u2A40\u2A42-\u2A4D\u2A50\u2A53-\u2A58\u2A5A-\u2A5D\u2A5F\u2A66\u2A6A\u2A6D-\u2A75\u2A77-\u2A9A\u2A9D-\u2AA2\u2AA4-\u2AB0\u2AB3-\u2AC8\u2ACB\u2ACC\u2ACF-\u2ADB\u2AE4\u2AE6-\u2AE9\u2AEB-\u2AF3\u2AFD\uFB00-\uFB04]|\uD835[\uDC9C\uDC9E\uDC9F\uDCA2\uDCA5\uDCA6\uDCA9-\uDCAC\uDCAE-\uDCB9\uDCBB\uDCBD-\uDCC3\uDCC5-\uDCCF\uDD04\uDD05\uDD07-\uDD0A\uDD0D-\uDD14\uDD16-\uDD1C\uDD1E-\uDD39\uDD3B-\uDD3E\uDD40-\uDD44\uDD46\uDD4A-\uDD50\uDD52-\uDD6B]/g;
        var encodeMap = { "­": "shy", "‌": "zwnj", "‍": "zwj", "‎": "lrm", "⁣": "ic", "⁢": "it", "⁡": "af", "‏": "rlm", "​": "ZeroWidthSpace", "⁠": "NoBreak", "̑": "DownBreve", "⃛": "tdot", "⃜": "DotDot", "	": "Tab", "\n": "NewLine", " ": "puncsp", " ": "MediumSpace", " ": "thinsp", " ": "hairsp", " ": "emsp13", " ": "ensp", " ": "emsp14", " ": "emsp", " ": "numsp", " ": "nbsp", "  ": "ThickSpace", "‾": "oline", "_": "lowbar", "‐": "dash", "–": "ndash", "—": "mdash", "―": "horbar", ",": "comma", ";": "semi", "⁏": "bsemi", ":": "colon", "⩴": "Colone", "!": "excl", "¡": "iexcl", "?": "quest", "¿": "iquest", ".": "period", "‥": "nldr", "…": "mldr", "·": "middot", "'": "apos", "‘": "lsquo", "’": "rsquo", "‚": "sbquo", "‹": "lsaquo", "›": "rsaquo", '"': "quot", "“": "ldquo", "”": "rdquo", "„": "bdquo", "«": "laquo", "»": "raquo", "(": "lpar", ")": "rpar", "[": "lsqb", "]": "rsqb", "{": "lcub", "}": "rcub", "⌈": "lceil", "⌉": "rceil", "⌊": "lfloor", "⌋": "rfloor", "⦅": "lopar", "⦆": "ropar", "⦋": "lbrke", "⦌": "rbrke", "⦍": "lbrkslu", "⦎": "rbrksld", "⦏": "lbrksld", "⦐": "rbrkslu", "⦑": "langd", "⦒": "rangd", "⦓": "lparlt", "⦔": "rpargt", "⦕": "gtlPar", "⦖": "ltrPar", "⟦": "lobrk", "⟧": "robrk", "⟨": "lang", "⟩": "rang", "⟪": "Lang", "⟫": "Rang", "⟬": "loang", "⟭": "roang", "❲": "lbbrk", "❳": "rbbrk", "‖": "Vert", "§": "sect", "¶": "para", "@": "commat", "*": "ast", "/": "sol", "undefined": null, "&": "amp", "#": "num", "%": "percnt", "‰": "permil", "‱": "pertenk", "†": "dagger", "‡": "Dagger", "•": "bull", "⁃": "hybull", "′": "prime", "″": "Prime", "‴": "tprime", "⁗": "qprime", "‵": "bprime", "⁁": "caret", "`": "grave", "´": "acute", "˜": "tilde", "^": "Hat", "¯": "macr", "˘": "breve", "˙": "dot", "¨": "die", "˚": "ring", "˝": "dblac", "¸": "cedil", "˛": "ogon", "ˆ": "circ", "ˇ": "caron", "°": "deg", "©": "copy", "®": "reg", "℗": "copysr", "℘": "wp", "℞": "rx", "℧": "mho", "℩": "iiota", "←": "larr", "↚": "nlarr", "→": "rarr", "↛": "nrarr", "↑": "uarr", "↓": "darr", "↔": "harr", "↮": "nharr", "↕": "varr", "↖": "nwarr", "↗": "nearr", "↘": "searr", "↙": "swarr", "↝": "rarrw", "↝̸": "nrarrw", "↞": "Larr", "↟": "Uarr", "↠": "Rarr", "↡": "Darr", "↢": "larrtl", "↣": "rarrtl", "↤": "mapstoleft", "↥": "mapstoup", "↦": "map", "↧": "mapstodown", "↩": "larrhk", "↪": "rarrhk", "↫": "larrlp", "↬": "rarrlp", "↭": "harrw", "↰": "lsh", "↱": "rsh", "↲": "ldsh", "↳": "rdsh", "↵": "crarr", "↶": "cularr", "↷": "curarr", "↺": "olarr", "↻": "orarr", "↼": "lharu", "↽": "lhard", "↾": "uharr", "↿": "uharl", "⇀": "rharu", "⇁": "rhard", "⇂": "dharr", "⇃": "dharl", "⇄": "rlarr", "⇅": "udarr", "⇆": "lrarr", "⇇": "llarr", "⇈": "uuarr", "⇉": "rrarr", "⇊": "ddarr", "⇋": "lrhar", "⇌": "rlhar", "⇐": "lArr", "⇍": "nlArr", "⇑": "uArr", "⇒": "rArr", "⇏": "nrArr", "⇓": "dArr", "⇔": "iff", "⇎": "nhArr", "⇕": "vArr", "⇖": "nwArr", "⇗": "neArr", "⇘": "seArr", "⇙": "swArr", "⇚": "lAarr", "⇛": "rAarr", "⇝": "zigrarr", "⇤": "larrb", "⇥": "rarrb", "⇵": "duarr", "⇽": "loarr", "⇾": "roarr", "⇿": "hoarr", "∀": "forall", "∁": "comp", "∂": "part", "∂̸": "npart", "∃": "exist", "∄": "nexist", "∅": "empty", "∇": "Del", "∈": "in", "∉": "notin", "∋": "ni", "∌": "notni", "϶": "bepsi", "∏": "prod", "∐": "coprod", "∑": "sum", "+": "plus", "±": "pm", "÷": "div", "×": "times", "<": "lt", "≮": "nlt", "<⃒": "nvlt", "=": "equals", "≠": "ne", "=⃥": "bne", "⩵": "Equal", ">": "gt", "≯": "ngt", ">⃒": "nvgt", "¬": "not", "|": "vert", "¦": "brvbar", "−": "minus", "∓": "mp", "∔": "plusdo", "⁄": "frasl", "∖": "setmn", "∗": "lowast", "∘": "compfn", "√": "Sqrt", "∝": "prop", "∞": "infin", "∟": "angrt", "∠": "ang", "∠⃒": "nang", "∡": "angmsd", "∢": "angsph", "∣": "mid", "∤": "nmid", "∥": "par", "∦": "npar", "∧": "and", "∨": "or", "∩": "cap", "∩︀": "caps", "∪": "cup", "∪︀": "cups", "∫": "int", "∬": "Int", "∭": "tint", "⨌": "qint", "∮": "oint", "∯": "Conint", "∰": "Cconint", "∱": "cwint", "∲": "cwconint", "∳": "awconint", "∴": "there4", "∵": "becaus", "∶": "ratio", "∷": "Colon", "∸": "minusd", "∺": "mDDot", "∻": "homtht", "∼": "sim", "≁": "nsim", "∼⃒": "nvsim", "∽": "bsim", "∽̱": "race", "∾": "ac", "∾̳": "acE", "∿": "acd", "≀": "wr", "≂": "esim", "≂̸": "nesim", "≃": "sime", "≄": "nsime", "≅": "cong", "≇": "ncong", "≆": "simne", "≈": "ap", "≉": "nap", "≊": "ape", "≋": "apid", "≋̸": "napid", "≌": "bcong", "≍": "CupCap", "≭": "NotCupCap", "≍⃒": "nvap", "≎": "bump", "≎̸": "nbump", "≏": "bumpe", "≏̸": "nbumpe", "≐": "doteq", "≐̸": "nedot", "≑": "eDot", "≒": "efDot", "≓": "erDot", "≔": "colone", "≕": "ecolon", "≖": "ecir", "≗": "cire", "≙": "wedgeq", "≚": "veeeq", "≜": "trie", "≟": "equest", "≡": "equiv", "≢": "nequiv", "≡⃥": "bnequiv", "≤": "le", "≰": "nle", "≤⃒": "nvle", "≥": "ge", "≱": "nge", "≥⃒": "nvge", "≦": "lE", "≦̸": "nlE", "≧": "gE", "≧̸": "ngE", "≨︀": "lvnE", "≨": "lnE", "≩": "gnE", "≩︀": "gvnE", "≪": "ll", "≪̸": "nLtv", "≪⃒": "nLt", "≫": "gg", "≫̸": "nGtv", "≫⃒": "nGt", "≬": "twixt", "≲": "lsim", "≴": "nlsim", "≳": "gsim", "≵": "ngsim", "≶": "lg", "≸": "ntlg", "≷": "gl", "≹": "ntgl", "≺": "pr", "⊀": "npr", "≻": "sc", "⊁": "nsc", "≼": "prcue", "⋠": "nprcue", "≽": "sccue", "⋡": "nsccue", "≾": "prsim", "≿": "scsim", "≿̸": "NotSucceedsTilde", "⊂": "sub", "⊄": "nsub", "⊂⃒": "vnsub", "⊃": "sup", "⊅": "nsup", "⊃⃒": "vnsup", "⊆": "sube", "⊈": "nsube", "⊇": "supe", "⊉": "nsupe", "⊊︀": "vsubne", "⊊": "subne", "⊋︀": "vsupne", "⊋": "supne", "⊍": "cupdot", "⊎": "uplus", "⊏": "sqsub", "⊏̸": "NotSquareSubset", "⊐": "sqsup", "⊐̸": "NotSquareSuperset", "⊑": "sqsube", "⋢": "nsqsube", "⊒": "sqsupe", "⋣": "nsqsupe", "⊓": "sqcap", "⊓︀": "sqcaps", "⊔": "sqcup", "⊔︀": "sqcups", "⊕": "oplus", "⊖": "ominus", "⊗": "otimes", "⊘": "osol", "⊙": "odot", "⊚": "ocir", "⊛": "oast", "⊝": "odash", "⊞": "plusb", "⊟": "minusb", "⊠": "timesb", "⊡": "sdotb", "⊢": "vdash", "⊬": "nvdash", "⊣": "dashv", "⊤": "top", "⊥": "bot", "⊧": "models", "⊨": "vDash", "⊭": "nvDash", "⊩": "Vdash", "⊮": "nVdash", "⊪": "Vvdash", "⊫": "VDash", "⊯": "nVDash", "⊰": "prurel", "⊲": "vltri", "⋪": "nltri", "⊳": "vrtri", "⋫": "nrtri", "⊴": "ltrie", "⋬": "nltrie", "⊴⃒": "nvltrie", "⊵": "rtrie", "⋭": "nrtrie", "⊵⃒": "nvrtrie", "⊶": "origof", "⊷": "imof", "⊸": "mumap", "⊹": "hercon", "⊺": "intcal", "⊻": "veebar", "⊽": "barvee", "⊾": "angrtvb", "⊿": "lrtri", "⋀": "Wedge", "⋁": "Vee", "⋂": "xcap", "⋃": "xcup", "⋄": "diam", "⋅": "sdot", "⋆": "Star", "⋇": "divonx", "⋈": "bowtie", "⋉": "ltimes", "⋊": "rtimes", "⋋": "lthree", "⋌": "rthree", "⋍": "bsime", "⋎": "cuvee", "⋏": "cuwed", "⋐": "Sub", "⋑": "Sup", "⋒": "Cap", "⋓": "Cup", "⋔": "fork", "⋕": "epar", "⋖": "ltdot", "⋗": "gtdot", "⋘": "Ll", "⋘̸": "nLl", "⋙": "Gg", "⋙̸": "nGg", "⋚︀": "lesg", "⋚": "leg", "⋛": "gel", "⋛︀": "gesl", "⋞": "cuepr", "⋟": "cuesc", "⋦": "lnsim", "⋧": "gnsim", "⋨": "prnsim", "⋩": "scnsim", "⋮": "vellip", "⋯": "ctdot", "⋰": "utdot", "⋱": "dtdot", "⋲": "disin", "⋳": "isinsv", "⋴": "isins", "⋵": "isindot", "⋵̸": "notindot", "⋶": "notinvc", "⋷": "notinvb", "⋹": "isinE", "⋹̸": "notinE", "⋺": "nisd", "⋻": "xnis", "⋼": "nis", "⋽": "notnivc", "⋾": "notnivb", "⌅": "barwed", "⌆": "Barwed", "⌌": "drcrop", "⌍": "dlcrop", "⌎": "urcrop", "⌏": "ulcrop", "⌐": "bnot", "⌒": "profline", "⌓": "profsurf", "⌕": "telrec", "⌖": "target", "⌜": "ulcorn", "⌝": "urcorn", "⌞": "dlcorn", "⌟": "drcorn", "⌢": "frown", "⌣": "smile", "⌭": "cylcty", "⌮": "profalar", "⌶": "topbot", "⌽": "ovbar", "⌿": "solbar", "⍼": "angzarr", "⎰": "lmoust", "⎱": "rmoust", "⎴": "tbrk", "⎵": "bbrk", "⎶": "bbrktbrk", "⏜": "OverParenthesis", "⏝": "UnderParenthesis", "⏞": "OverBrace", "⏟": "UnderBrace", "⏢": "trpezium", "⏧": "elinters", "␣": "blank", "─": "boxh", "│": "boxv", "┌": "boxdr", "┐": "boxdl", "└": "boxur", "┘": "boxul", "├": "boxvr", "┤": "boxvl", "┬": "boxhd", "┴": "boxhu", "┼": "boxvh", "═": "boxH", "║": "boxV", "╒": "boxdR", "╓": "boxDr", "╔": "boxDR", "╕": "boxdL", "╖": "boxDl", "╗": "boxDL", "╘": "boxuR", "╙": "boxUr", "╚": "boxUR", "╛": "boxuL", "╜": "boxUl", "╝": "boxUL", "╞": "boxvR", "╟": "boxVr", "╠": "boxVR", "╡": "boxvL", "╢": "boxVl", "╣": "boxVL", "╤": "boxHd", "╥": "boxhD", "╦": "boxHD", "╧": "boxHu", "╨": "boxhU", "╩": "boxHU", "╪": "boxvH", "╫": "boxVh", "╬": "boxVH", "▀": "uhblk", "▄": "lhblk", "█": "block", "░": "blk14", "▒": "blk12", "▓": "blk34", "□": "squ", "▪": "squf", "▫": "EmptyVerySmallSquare", "▭": "rect", "▮": "marker", "▱": "fltns", "△": "xutri", "▴": "utrif", "▵": "utri", "▸": "rtrif", "▹": "rtri", "▽": "xdtri", "▾": "dtrif", "▿": "dtri", "◂": "ltrif", "◃": "ltri", "◊": "loz", "○": "cir", "◬": "tridot", "◯": "xcirc", "◸": "ultri", "◹": "urtri", "◺": "lltri", "◻": "EmptySmallSquare", "◼": "FilledSmallSquare", "★": "starf", "☆": "star", "☎": "phone", "♀": "female", "♂": "male", "♠": "spades", "♣": "clubs", "♥": "hearts", "♦": "diams", "♪": "sung", "✓": "check", "✗": "cross", "✠": "malt", "✶": "sext", "❘": "VerticalSeparator", "⟈": "bsolhsub", "⟉": "suphsol", "⟵": "xlarr", "⟶": "xrarr", "⟷": "xharr", "⟸": "xlArr", "⟹": "xrArr", "⟺": "xhArr", "⟼": "xmap", "⟿": "dzigrarr", "⤂": "nvlArr", "⤃": "nvrArr", "⤄": "nvHarr", "⤅": "Map", "⤌": "lbarr", "⤍": "rbarr", "⤎": "lBarr", "⤏": "rBarr", "⤐": "RBarr", "⤑": "DDotrahd", "⤒": "UpArrowBar", "⤓": "DownArrowBar", "⤖": "Rarrtl", "⤙": "latail", "⤚": "ratail", "⤛": "lAtail", "⤜": "rAtail", "⤝": "larrfs", "⤞": "rarrfs", "⤟": "larrbfs", "⤠": "rarrbfs", "⤣": "nwarhk", "⤤": "nearhk", "⤥": "searhk", "⤦": "swarhk", "⤧": "nwnear", "⤨": "toea", "⤩": "tosa", "⤪": "swnwar", "⤳": "rarrc", "⤳̸": "nrarrc", "⤵": "cudarrr", "⤶": "ldca", "⤷": "rdca", "⤸": "cudarrl", "⤹": "larrpl", "⤼": "curarrm", "⤽": "cularrp", "⥅": "rarrpl", "⥈": "harrcir", "⥉": "Uarrocir", "⥊": "lurdshar", "⥋": "ldrushar", "⥎": "LeftRightVector", "⥏": "RightUpDownVector", "⥐": "DownLeftRightVector", "⥑": "LeftUpDownVector", "⥒": "LeftVectorBar", "⥓": "RightVectorBar", "⥔": "RightUpVectorBar", "⥕": "RightDownVectorBar", "⥖": "DownLeftVectorBar", "⥗": "DownRightVectorBar", "⥘": "LeftUpVectorBar", "⥙": "LeftDownVectorBar", "⥚": "LeftTeeVector", "⥛": "RightTeeVector", "⥜": "RightUpTeeVector", "⥝": "RightDownTeeVector", "⥞": "DownLeftTeeVector", "⥟": "DownRightTeeVector", "⥠": "LeftUpTeeVector", "⥡": "LeftDownTeeVector", "⥢": "lHar", "⥣": "uHar", "⥤": "rHar", "⥥": "dHar", "⥦": "luruhar", "⥧": "ldrdhar", "⥨": "ruluhar", "⥩": "rdldhar", "⥪": "lharul", "⥫": "llhard", "⥬": "rharul", "⥭": "lrhard", "⥮": "udhar", "⥯": "duhar", "⥰": "RoundImplies", "⥱": "erarr", "⥲": "simrarr", "⥳": "larrsim", "⥴": "rarrsim", "⥵": "rarrap", "⥶": "ltlarr", "⥸": "gtrarr", "⥹": "subrarr", "⥻": "suplarr", "⥼": "lfisht", "⥽": "rfisht", "⥾": "ufisht", "⥿": "dfisht", "⦚": "vzigzag", "⦜": "vangrt", "⦝": "angrtvbd", "⦤": "ange", "⦥": "range", "⦦": "dwangle", "⦧": "uwangle", "⦨": "angmsdaa", "⦩": "angmsdab", "⦪": "angmsdac", "⦫": "angmsdad", "⦬": "angmsdae", "⦭": "angmsdaf", "⦮": "angmsdag", "⦯": "angmsdah", "⦰": "bemptyv", "⦱": "demptyv", "⦲": "cemptyv", "⦳": "raemptyv", "⦴": "laemptyv", "⦵": "ohbar", "⦶": "omid", "⦷": "opar", "⦹": "operp", "⦻": "olcross", "⦼": "odsold", "⦾": "olcir", "⦿": "ofcir", "⧀": "olt", "⧁": "ogt", "⧂": "cirscir", "⧃": "cirE", "⧄": "solb", "⧅": "bsolb", "⧉": "boxbox", "⧍": "trisb", "⧎": "rtriltri", "⧏": "LeftTriangleBar", "⧏̸": "NotLeftTriangleBar", "⧐": "RightTriangleBar", "⧐̸": "NotRightTriangleBar", "⧜": "iinfin", "⧝": "infintie", "⧞": "nvinfin", "⧣": "eparsl", "⧤": "smeparsl", "⧥": "eqvparsl", "⧫": "lozf", "⧴": "RuleDelayed", "⧶": "dsol", "⨀": "xodot", "⨁": "xoplus", "⨂": "xotime", "⨄": "xuplus", "⨆": "xsqcup", "⨍": "fpartint", "⨐": "cirfnint", "⨑": "awint", "⨒": "rppolint", "⨓": "scpolint", "⨔": "npolint", "⨕": "pointint", "⨖": "quatint", "⨗": "intlarhk", "⨢": "pluscir", "⨣": "plusacir", "⨤": "simplus", "⨥": "plusdu", "⨦": "plussim", "⨧": "plustwo", "⨩": "mcomma", "⨪": "minusdu", "⨭": "loplus", "⨮": "roplus", "⨯": "Cross", "⨰": "timesd", "⨱": "timesbar", "⨳": "smashp", "⨴": "lotimes", "⨵": "rotimes", "⨶": "otimesas", "⨷": "Otimes", "⨸": "odiv", "⨹": "triplus", "⨺": "triminus", "⨻": "tritime", "⨼": "iprod", "⨿": "amalg", "⩀": "capdot", "⩂": "ncup", "⩃": "ncap", "⩄": "capand", "⩅": "cupor", "⩆": "cupcap", "⩇": "capcup", "⩈": "cupbrcap", "⩉": "capbrcup", "⩊": "cupcup", "⩋": "capcap", "⩌": "ccups", "⩍": "ccaps", "⩐": "ccupssm", "⩓": "And", "⩔": "Or", "⩕": "andand", "⩖": "oror", "⩗": "orslope", "⩘": "andslope", "⩚": "andv", "⩛": "orv", "⩜": "andd", "⩝": "ord", "⩟": "wedbar", "⩦": "sdote", "⩪": "simdot", "⩭": "congdot", "⩭̸": "ncongdot", "⩮": "easter", "⩯": "apacir", "⩰": "apE", "⩰̸": "napE", "⩱": "eplus", "⩲": "pluse", "⩳": "Esim", "⩷": "eDDot", "⩸": "equivDD", "⩹": "ltcir", "⩺": "gtcir", "⩻": "ltquest", "⩼": "gtquest", "⩽": "les", "⩽̸": "nles", "⩾": "ges", "⩾̸": "nges", "⩿": "lesdot", "⪀": "gesdot", "⪁": "lesdoto", "⪂": "gesdoto", "⪃": "lesdotor", "⪄": "gesdotol", "⪅": "lap", "⪆": "gap", "⪇": "lne", "⪈": "gne", "⪉": "lnap", "⪊": "gnap", "⪋": "lEg", "⪌": "gEl", "⪍": "lsime", "⪎": "gsime", "⪏": "lsimg", "⪐": "gsiml", "⪑": "lgE", "⪒": "glE", "⪓": "lesges", "⪔": "gesles", "⪕": "els", "⪖": "egs", "⪗": "elsdot", "⪘": "egsdot", "⪙": "el", "⪚": "eg", "⪝": "siml", "⪞": "simg", "⪟": "simlE", "⪠": "simgE", "⪡": "LessLess", "⪡̸": "NotNestedLessLess", "⪢": "GreaterGreater", "⪢̸": "NotNestedGreaterGreater", "⪤": "glj", "⪥": "gla", "⪦": "ltcc", "⪧": "gtcc", "⪨": "lescc", "⪩": "gescc", "⪪": "smt", "⪫": "lat", "⪬": "smte", "⪬︀": "smtes", "⪭": "late", "⪭︀": "lates", "⪮": "bumpE", "⪯": "pre", "⪯̸": "npre", "⪰": "sce", "⪰̸": "nsce", "⪳": "prE", "⪴": "scE", "⪵": "prnE", "⪶": "scnE", "⪷": "prap", "⪸": "scap", "⪹": "prnap", "⪺": "scnap", "⪻": "Pr", "⪼": "Sc", "⪽": "subdot", "⪾": "supdot", "⪿": "subplus", "⫀": "supplus", "⫁": "submult", "⫂": "supmult", "⫃": "subedot", "⫄": "supedot", "⫅": "subE", "⫅̸": "nsubE", "⫆": "supE", "⫆̸": "nsupE", "⫇": "subsim", "⫈": "supsim", "⫋︀": "vsubnE", "⫋": "subnE", "⫌︀": "vsupnE", "⫌": "supnE", "⫏": "csub", "⫐": "csup", "⫑": "csube", "⫒": "csupe", "⫓": "subsup", "⫔": "supsub", "⫕": "subsub", "⫖": "supsup", "⫗": "suphsub", "⫘": "supdsub", "⫙": "forkv", "⫚": "topfork", "⫛": "mlcp", "⫤": "Dashv", "⫦": "Vdashl", "⫧": "Barv", "⫨": "vBar", "⫩": "vBarv", "⫫": "Vbar", "⫬": "Not", "⫭": "bNot", "⫮": "rnmid", "⫯": "cirmid", "⫰": "midcir", "⫱": "topcir", "⫲": "nhpar", "⫳": "parsim", "⫽": "parsl", "⫽⃥": "nparsl", "♭": "flat", "♮": "natur", "♯": "sharp", "¤": "curren", "¢": "cent", "$": "dollar", "£": "pound", "¥": "yen", "€": "euro", "¹": "sup1", "½": "half", "⅓": "frac13", "¼": "frac14", "⅕": "frac15", "⅙": "frac16", "⅛": "frac18", "²": "sup2", "⅔": "frac23", "⅖": "frac25", "³": "sup3", "¾": "frac34", "⅗": "frac35", "⅜": "frac38", "⅘": "frac45", "⅚": "frac56", "⅝": "frac58", "⅞": "frac78", "𝒶": "ascr", "𝕒": "aopf", "𝔞": "afr", "𝔸": "Aopf", "𝔄": "Afr", "𝒜": "Ascr", "ª": "ordf", "á": "aacute", "Á": "Aacute", "à": "agrave", "À": "Agrave", "ă": "abreve", "Ă": "Abreve", "â": "acirc", "Â": "Acirc", "å": "aring", "Å": "angst", "ä": "auml", "Ä": "Auml", "ã": "atilde", "Ã": "Atilde", "ą": "aogon", "Ą": "Aogon", "ā": "amacr", "Ā": "Amacr", "æ": "aelig", "Æ": "AElig", "𝒷": "bscr", "𝕓": "bopf", "𝔟": "bfr", "𝔹": "Bopf", "ℬ": "Bscr", "𝔅": "Bfr", "𝔠": "cfr", "𝒸": "cscr", "𝕔": "copf", "ℭ": "Cfr", "𝒞": "Cscr", "ℂ": "Copf", "ć": "cacute", "Ć": "Cacute", "ĉ": "ccirc", "Ĉ": "Ccirc", "č": "ccaron", "Č": "Ccaron", "ċ": "cdot", "Ċ": "Cdot", "ç": "ccedil", "Ç": "Ccedil", "℅": "incare", "𝔡": "dfr", "ⅆ": "dd", "𝕕": "dopf", "𝒹": "dscr", "𝒟": "Dscr", "𝔇": "Dfr", "ⅅ": "DD", "𝔻": "Dopf", "ď": "dcaron", "Ď": "Dcaron", "đ": "dstrok", "Đ": "Dstrok", "ð": "eth", "Ð": "ETH", "ⅇ": "ee", "ℯ": "escr", "𝔢": "efr", "𝕖": "eopf", "ℰ": "Escr", "𝔈": "Efr", "𝔼": "Eopf", "é": "eacute", "É": "Eacute", "è": "egrave", "È": "Egrave", "ê": "ecirc", "Ê": "Ecirc", "ě": "ecaron", "Ě": "Ecaron", "ë": "euml", "Ë": "Euml", "ė": "edot", "Ė": "Edot", "ę": "eogon", "Ę": "Eogon", "ē": "emacr", "Ē": "Emacr", "𝔣": "ffr", "𝕗": "fopf", "𝒻": "fscr", "𝔉": "Ffr", "𝔽": "Fopf", "ℱ": "Fscr", "ﬀ": "fflig", "ﬃ": "ffilig", "ﬄ": "ffllig", "ﬁ": "filig", "fj": "fjlig", "ﬂ": "fllig", "ƒ": "fnof", "ℊ": "gscr", "𝕘": "gopf", "𝔤": "gfr", "𝒢": "Gscr", "𝔾": "Gopf", "𝔊": "Gfr", "ǵ": "gacute", "ğ": "gbreve", "Ğ": "Gbreve", "ĝ": "gcirc", "Ĝ": "Gcirc", "ġ": "gdot", "Ġ": "Gdot", "Ģ": "Gcedil", "𝔥": "hfr", "ℎ": "planckh", "𝒽": "hscr", "𝕙": "hopf", "ℋ": "Hscr", "ℌ": "Hfr", "ℍ": "Hopf", "ĥ": "hcirc", "Ĥ": "Hcirc", "ℏ": "hbar", "ħ": "hstrok", "Ħ": "Hstrok", "𝕚": "iopf", "𝔦": "ifr", "𝒾": "iscr", "ⅈ": "ii", "𝕀": "Iopf", "ℐ": "Iscr", "ℑ": "Im", "í": "iacute", "Í": "Iacute", "ì": "igrave", "Ì": "Igrave", "î": "icirc", "Î": "Icirc", "ï": "iuml", "Ï": "Iuml", "ĩ": "itilde", "Ĩ": "Itilde", "İ": "Idot", "į": "iogon", "Į": "Iogon", "ī": "imacr", "Ī": "Imacr", "ĳ": "ijlig", "Ĳ": "IJlig", "ı": "imath", "𝒿": "jscr", "𝕛": "jopf", "𝔧": "jfr", "𝒥": "Jscr", "𝔍": "Jfr", "𝕁": "Jopf", "ĵ": "jcirc", "Ĵ": "Jcirc", "ȷ": "jmath", "𝕜": "kopf", "𝓀": "kscr", "𝔨": "kfr", "𝒦": "Kscr", "𝕂": "Kopf", "𝔎": "Kfr", "ķ": "kcedil", "Ķ": "Kcedil", "𝔩": "lfr", "𝓁": "lscr", "ℓ": "ell", "𝕝": "lopf", "ℒ": "Lscr", "𝔏": "Lfr", "𝕃": "Lopf", "ĺ": "lacute", "Ĺ": "Lacute", "ľ": "lcaron", "Ľ": "Lcaron", "ļ": "lcedil", "Ļ": "Lcedil", "ł": "lstrok", "Ł": "Lstrok", "ŀ": "lmidot", "Ŀ": "Lmidot", "𝔪": "mfr", "𝕞": "mopf", "𝓂": "mscr", "𝔐": "Mfr", "𝕄": "Mopf", "ℳ": "Mscr", "𝔫": "nfr", "𝕟": "nopf", "𝓃": "nscr", "ℕ": "Nopf", "𝒩": "Nscr", "𝔑": "Nfr", "ń": "nacute", "Ń": "Nacute", "ň": "ncaron", "Ň": "Ncaron", "ñ": "ntilde", "Ñ": "Ntilde", "ņ": "ncedil", "Ņ": "Ncedil", "№": "numero", "ŋ": "eng", "Ŋ": "ENG", "𝕠": "oopf", "𝔬": "ofr", "ℴ": "oscr", "𝒪": "Oscr", "𝔒": "Ofr", "𝕆": "Oopf", "º": "ordm", "ó": "oacute", "Ó": "Oacute", "ò": "ograve", "Ò": "Ograve", "ô": "ocirc", "Ô": "Ocirc", "ö": "ouml", "Ö": "Ouml", "ő": "odblac", "Ő": "Odblac", "õ": "otilde", "Õ": "Otilde", "ø": "oslash", "Ø": "Oslash", "ō": "omacr", "Ō": "Omacr", "œ": "oelig", "Œ": "OElig", "𝔭": "pfr", "𝓅": "pscr", "𝕡": "popf", "ℙ": "Popf", "𝔓": "Pfr", "𝒫": "Pscr", "𝕢": "qopf", "𝔮": "qfr", "𝓆": "qscr", "𝒬": "Qscr", "𝔔": "Qfr", "ℚ": "Qopf", "ĸ": "kgreen", "𝔯": "rfr", "𝕣": "ropf", "𝓇": "rscr", "ℛ": "Rscr", "ℜ": "Re", "ℝ": "Ropf", "ŕ": "racute", "Ŕ": "Racute", "ř": "rcaron", "Ř": "Rcaron", "ŗ": "rcedil", "Ŗ": "Rcedil", "𝕤": "sopf", "𝓈": "sscr", "𝔰": "sfr", "𝕊": "Sopf", "𝔖": "Sfr", "𝒮": "Sscr", "Ⓢ": "oS", "ś": "sacute", "Ś": "Sacute", "ŝ": "scirc", "Ŝ": "Scirc", "š": "scaron", "Š": "Scaron", "ş": "scedil", "Ş": "Scedil", "ß": "szlig", "𝔱": "tfr", "𝓉": "tscr", "𝕥": "topf", "𝒯": "Tscr", "𝔗": "Tfr", "𝕋": "Topf", "ť": "tcaron", "Ť": "Tcaron", "ţ": "tcedil", "Ţ": "Tcedil", "™": "trade", "ŧ": "tstrok", "Ŧ": "Tstrok", "𝓊": "uscr", "𝕦": "uopf", "𝔲": "ufr", "𝕌": "Uopf", "𝔘": "Ufr", "𝒰": "Uscr", "ú": "uacute", "Ú": "Uacute", "ù": "ugrave", "Ù": "Ugrave", "ŭ": "ubreve", "Ŭ": "Ubreve", "û": "ucirc", "Û": "Ucirc", "ů": "uring", "Ů": "Uring", "ü": "uuml", "Ü": "Uuml", "ű": "udblac", "Ű": "Udblac", "ũ": "utilde", "Ũ": "Utilde", "ų": "uogon", "Ų": "Uogon", "ū": "umacr", "Ū": "Umacr", "𝔳": "vfr", "𝕧": "vopf", "𝓋": "vscr", "𝔙": "Vfr", "𝕍": "Vopf", "𝒱": "Vscr", "𝕨": "wopf", "𝓌": "wscr", "𝔴": "wfr", "𝒲": "Wscr", "𝕎": "Wopf", "𝔚": "Wfr", "ŵ": "wcirc", "Ŵ": "Wcirc", "𝔵": "xfr", "𝓍": "xscr", "𝕩": "xopf", "𝕏": "Xopf", "𝔛": "Xfr", "𝒳": "Xscr", "𝔶": "yfr", "𝓎": "yscr", "𝕪": "yopf", "𝒴": "Yscr", "𝔜": "Yfr", "𝕐": "Yopf", "ý": "yacute", "Ý": "Yacute", "ŷ": "ycirc", "Ŷ": "Ycirc", "ÿ": "yuml", "Ÿ": "Yuml", "𝓏": "zscr", "𝔷": "zfr", "𝕫": "zopf", "ℨ": "Zfr", "ℤ": "Zopf", "𝒵": "Zscr", "ź": "zacute", "Ź": "Zacute", "ž": "zcaron", "Ž": "Zcaron", "ż": "zdot", "Ż": "Zdot", "Ƶ": "imped", "þ": "thorn", "Þ": "THORN", "ŉ": "napos", "α": "alpha", "Α": "Alpha", "β": "beta", "Β": "Beta", "γ": "gamma", "Γ": "Gamma", "δ": "delta", "Δ": "Delta", "ε": "epsi", "ϵ": "epsiv", "Ε": "Epsilon", "ϝ": "gammad", "Ϝ": "Gammad", "ζ": "zeta", "Ζ": "Zeta", "η": "eta", "Η": "Eta", "θ": "theta", "ϑ": "thetav", "Θ": "Theta", "ι": "iota", "Ι": "Iota", "κ": "kappa", "ϰ": "kappav", "Κ": "Kappa", "λ": "lambda", "Λ": "Lambda", "μ": "mu", "µ": "micro", "Μ": "Mu", "ν": "nu", "Ν": "Nu", "ξ": "xi", "Ξ": "Xi", "ο": "omicron", "Ο": "Omicron", "π": "pi", "ϖ": "piv", "Π": "Pi", "ρ": "rho", "ϱ": "rhov", "Ρ": "Rho", "σ": "sigma", "Σ": "Sigma", "ς": "sigmaf", "τ": "tau", "Τ": "Tau", "υ": "upsi", "Υ": "Upsilon", "ϒ": "Upsi", "φ": "phi", "ϕ": "phiv", "Φ": "Phi", "χ": "chi", "Χ": "Chi", "ψ": "psi", "Ψ": "Psi", "ω": "omega", "Ω": "ohm", "а": "acy", "А": "Acy", "б": "bcy", "Б": "Bcy", "в": "vcy", "В": "Vcy", "г": "gcy", "Г": "Gcy", "ѓ": "gjcy", "Ѓ": "GJcy", "д": "dcy", "Д": "Dcy", "ђ": "djcy", "Ђ": "DJcy", "е": "iecy", "Е": "IEcy", "ё": "iocy", "Ё": "IOcy", "є": "jukcy", "Є": "Jukcy", "ж": "zhcy", "Ж": "ZHcy", "з": "zcy", "З": "Zcy", "ѕ": "dscy", "Ѕ": "DScy", "и": "icy", "И": "Icy", "і": "iukcy", "І": "Iukcy", "ї": "yicy", "Ї": "YIcy", "й": "jcy", "Й": "Jcy", "ј": "jsercy", "Ј": "Jsercy", "к": "kcy", "К": "Kcy", "ќ": "kjcy", "Ќ": "KJcy", "л": "lcy", "Л": "Lcy", "љ": "ljcy", "Љ": "LJcy", "м": "mcy", "М": "Mcy", "н": "ncy", "Н": "Ncy", "њ": "njcy", "Њ": "NJcy", "о": "ocy", "О": "Ocy", "п": "pcy", "П": "Pcy", "р": "rcy", "Р": "Rcy", "с": "scy", "С": "Scy", "т": "tcy", "Т": "Tcy", "ћ": "tshcy", "Ћ": "TSHcy", "у": "ucy", "У": "Ucy", "ў": "ubrcy", "Ў": "Ubrcy", "ф": "fcy", "Ф": "Fcy", "х": "khcy", "Х": "KHcy", "ц": "tscy", "Ц": "TScy", "ч": "chcy", "Ч": "CHcy", "џ": "dzcy", "Џ": "DZcy", "ш": "shcy", "Ш": "SHcy", "щ": "shchcy", "Щ": "SHCHcy", "ъ": "hardcy", "Ъ": "HARDcy", "ы": "ycy", "Ы": "Ycy", "ь": "softcy", "Ь": "SOFTcy", "э": "ecy", "Э": "Ecy", "ю": "yucy", "Ю": "YUcy", "я": "yacy", "Я": "YAcy", "ℵ": "aleph", "ℶ": "beth", "ℷ": "gimel", "ℸ": "daleth" };
        var regexEscape = /["&'<>`]/g;
        var escapeMap = {
          '"': "&quot;",
          "&": "&amp;",
          "'": "&#x27;",
          "<": "&lt;",
          // See https://mathiasbynens.be/notes/ambiguous-ampersands: in HTML, the
          // following is not strictly necessary unless it’s part of a tag or an
          // unquoted attribute value. We’re only escaping it to support those
          // situations, and for XML support.
          ">": "&gt;",
          // In Internet Explorer ≤ 8, the backtick character can be used
          // to break out of (un)quoted attribute values or HTML comments.
          // See http://html5sec.org/#102, http://html5sec.org/#108, and
          // http://html5sec.org/#133.
          "`": "&#x60;"
        };
        var regexInvalidEntity = /&#(?:[xX][^a-fA-F0-9]|[^0-9xX])/;
        var regexInvalidRawCodePoint = /[\0-\x08\x0B\x0E-\x1F\x7F-\x9F\uFDD0-\uFDEF\uFFFE\uFFFF]|[\uD83F\uD87F\uD8BF\uD8FF\uD93F\uD97F\uD9BF\uD9FF\uDA3F\uDA7F\uDABF\uDAFF\uDB3F\uDB7F\uDBBF\uDBFF][\uDFFE\uDFFF]|[\uD800-\uDBFF](?![\uDC00-\uDFFF])|(?:[^\uD800-\uDBFF]|^)[\uDC00-\uDFFF]/;
        var regexDecode = /&(CounterClockwiseContourIntegral|DoubleLongLeftRightArrow|ClockwiseContourIntegral|NotNestedGreaterGreater|NotSquareSupersetEqual|DiacriticalDoubleAcute|NotRightTriangleEqual|NotSucceedsSlantEqual|NotPrecedesSlantEqual|CloseCurlyDoubleQuote|NegativeVeryThinSpace|DoubleContourIntegral|FilledVerySmallSquare|CapitalDifferentialD|OpenCurlyDoubleQuote|EmptyVerySmallSquare|NestedGreaterGreater|DoubleLongRightArrow|NotLeftTriangleEqual|NotGreaterSlantEqual|ReverseUpEquilibrium|DoubleLeftRightArrow|NotSquareSubsetEqual|NotDoubleVerticalBar|RightArrowLeftArrow|NotGreaterFullEqual|NotRightTriangleBar|SquareSupersetEqual|DownLeftRightVector|DoubleLongLeftArrow|leftrightsquigarrow|LeftArrowRightArrow|NegativeMediumSpace|blacktriangleright|RightDownVectorBar|PrecedesSlantEqual|RightDoubleBracket|SucceedsSlantEqual|NotLeftTriangleBar|RightTriangleEqual|SquareIntersection|RightDownTeeVector|ReverseEquilibrium|NegativeThickSpace|longleftrightarrow|Longleftrightarrow|LongLeftRightArrow|DownRightTeeVector|DownRightVectorBar|GreaterSlantEqual|SquareSubsetEqual|LeftDownVectorBar|LeftDoubleBracket|VerticalSeparator|rightleftharpoons|NotGreaterGreater|NotSquareSuperset|blacktriangleleft|blacktriangledown|NegativeThinSpace|LeftDownTeeVector|NotLessSlantEqual|leftrightharpoons|DoubleUpDownArrow|DoubleVerticalBar|LeftTriangleEqual|FilledSmallSquare|twoheadrightarrow|NotNestedLessLess|DownLeftTeeVector|DownLeftVectorBar|RightAngleBracket|NotTildeFullEqual|NotReverseElement|RightUpDownVector|DiacriticalTilde|NotSucceedsTilde|circlearrowright|NotPrecedesEqual|rightharpoondown|DoubleRightArrow|NotSucceedsEqual|NonBreakingSpace|NotRightTriangle|LessEqualGreater|RightUpTeeVector|LeftAngleBracket|GreaterFullEqual|DownArrowUpArrow|RightUpVectorBar|twoheadleftarrow|GreaterEqualLess|downharpoonright|RightTriangleBar|ntrianglerighteq|NotSupersetEqual|LeftUpDownVector|DiacriticalAcute|rightrightarrows|vartriangleright|UpArrowDownArrow|DiacriticalGrave|UnderParenthesis|EmptySmallSquare|LeftUpVectorBar|leftrightarrows|DownRightVector|downharpoonleft|trianglerighteq|ShortRightArrow|OverParenthesis|DoubleLeftArrow|DoubleDownArrow|NotSquareSubset|bigtriangledown|ntrianglelefteq|UpperRightArrow|curvearrowright|vartriangleleft|NotLeftTriangle|nleftrightarrow|LowerRightArrow|NotHumpDownHump|NotGreaterTilde|rightthreetimes|LeftUpTeeVector|NotGreaterEqual|straightepsilon|LeftTriangleBar|rightsquigarrow|ContourIntegral|rightleftarrows|CloseCurlyQuote|RightDownVector|LeftRightVector|nLeftrightarrow|leftharpoondown|circlearrowleft|SquareSuperset|OpenCurlyQuote|hookrightarrow|HorizontalLine|DiacriticalDot|NotLessGreater|ntriangleright|DoubleRightTee|InvisibleComma|InvisibleTimes|LowerLeftArrow|DownLeftVector|NotSubsetEqual|curvearrowleft|trianglelefteq|NotVerticalBar|TildeFullEqual|downdownarrows|NotGreaterLess|RightTeeVector|ZeroWidthSpace|looparrowright|LongRightArrow|doublebarwedge|ShortLeftArrow|ShortDownArrow|RightVectorBar|GreaterGreater|ReverseElement|rightharpoonup|LessSlantEqual|leftthreetimes|upharpoonright|rightarrowtail|LeftDownVector|Longrightarrow|NestedLessLess|UpperLeftArrow|nshortparallel|leftleftarrows|leftrightarrow|Leftrightarrow|LeftRightArrow|longrightarrow|upharpoonleft|RightArrowBar|ApplyFunction|LeftTeeVector|leftarrowtail|NotEqualTilde|varsubsetneqq|varsupsetneqq|RightTeeArrow|SucceedsEqual|SucceedsTilde|LeftVectorBar|SupersetEqual|hookleftarrow|DifferentialD|VerticalTilde|VeryThinSpace|blacktriangle|bigtriangleup|LessFullEqual|divideontimes|leftharpoonup|UpEquilibrium|ntriangleleft|RightTriangle|measuredangle|shortparallel|longleftarrow|Longleftarrow|LongLeftArrow|DoubleLeftTee|Poincareplane|PrecedesEqual|triangleright|DoubleUpArrow|RightUpVector|fallingdotseq|looparrowleft|PrecedesTilde|NotTildeEqual|NotTildeTilde|smallsetminus|Proportional|triangleleft|triangledown|UnderBracket|NotHumpEqual|exponentiale|ExponentialE|NotLessTilde|HilbertSpace|RightCeiling|blacklozenge|varsupsetneq|HumpDownHump|GreaterEqual|VerticalLine|LeftTeeArrow|NotLessEqual|DownTeeArrow|LeftTriangle|varsubsetneq|Intersection|NotCongruent|DownArrowBar|LeftUpVector|LeftArrowBar|risingdotseq|GreaterTilde|RoundImplies|SquareSubset|ShortUpArrow|NotSuperset|quaternions|precnapprox|backepsilon|preccurlyeq|OverBracket|blacksquare|MediumSpace|VerticalBar|circledcirc|circleddash|CircleMinus|CircleTimes|LessGreater|curlyeqprec|curlyeqsucc|diamondsuit|UpDownArrow|Updownarrow|RuleDelayed|Rrightarrow|updownarrow|RightVector|nRightarrow|nrightarrow|eqslantless|LeftCeiling|Equilibrium|SmallCircle|expectation|NotSucceeds|thickapprox|GreaterLess|SquareUnion|NotPrecedes|NotLessLess|straightphi|succnapprox|succcurlyeq|SubsetEqual|sqsupseteq|Proportion|Laplacetrf|ImaginaryI|supsetneqq|NotGreater|gtreqqless|NotElement|ThickSpace|TildeEqual|TildeTilde|Fouriertrf|rmoustache|EqualTilde|eqslantgtr|UnderBrace|LeftVector|UpArrowBar|nLeftarrow|nsubseteqq|subsetneqq|nsupseteqq|nleftarrow|succapprox|lessapprox|UpTeeArrow|upuparrows|curlywedge|lesseqqgtr|varepsilon|varnothing|RightFloor|complement|CirclePlus|sqsubseteq|Lleftarrow|circledast|RightArrow|Rightarrow|rightarrow|lmoustache|Bernoullis|precapprox|mapstoleft|mapstodown|longmapsto|dotsquare|downarrow|DoubleDot|nsubseteq|supsetneq|leftarrow|nsupseteq|subsetneq|ThinSpace|ngeqslant|subseteqq|HumpEqual|NotSubset|triangleq|NotCupCap|lesseqgtr|heartsuit|TripleDot|Leftarrow|Coproduct|Congruent|varpropto|complexes|gvertneqq|LeftArrow|LessTilde|supseteqq|MinusPlus|CircleDot|nleqslant|NotExists|gtreqless|nparallel|UnionPlus|LeftFloor|checkmark|CenterDot|centerdot|Mellintrf|gtrapprox|bigotimes|OverBrace|spadesuit|therefore|pitchfork|rationals|PlusMinus|Backslash|Therefore|DownBreve|backsimeq|backprime|DownArrow|nshortmid|Downarrow|lvertneqq|eqvparsl|imagline|imagpart|infintie|integers|Integral|intercal|LessLess|Uarrocir|intlarhk|sqsupset|angmsdaf|sqsubset|llcorner|vartheta|cupbrcap|lnapprox|Superset|SuchThat|succnsim|succneqq|angmsdag|biguplus|curlyvee|trpezium|Succeeds|NotTilde|bigwedge|angmsdah|angrtvbd|triminus|cwconint|fpartint|lrcorner|smeparsl|subseteq|urcorner|lurdshar|laemptyv|DDotrahd|approxeq|ldrushar|awconint|mapstoup|backcong|shortmid|triangle|geqslant|gesdotol|timesbar|circledR|circledS|setminus|multimap|naturals|scpolint|ncongdot|RightTee|boxminus|gnapprox|boxtimes|andslope|thicksim|angmsdaa|varsigma|cirfnint|rtriltri|angmsdab|rppolint|angmsdac|barwedge|drbkarow|clubsuit|thetasym|bsolhsub|capbrcup|dzigrarr|doteqdot|DotEqual|dotminus|UnderBar|NotEqual|realpart|otimesas|ulcorner|hksearow|hkswarow|parallel|PartialD|elinters|emptyset|plusacir|bbrktbrk|angmsdad|pointint|bigoplus|angmsdae|Precedes|bigsqcup|varkappa|notindot|supseteq|precneqq|precnsim|profalar|profline|profsurf|leqslant|lesdotor|raemptyv|subplus|notnivb|notnivc|subrarr|zigrarr|vzigzag|submult|subedot|Element|between|cirscir|larrbfs|larrsim|lotimes|lbrksld|lbrkslu|lozenge|ldrdhar|dbkarow|bigcirc|epsilon|simrarr|simplus|ltquest|Epsilon|luruhar|gtquest|maltese|npolint|eqcolon|npreceq|bigodot|ddagger|gtrless|bnequiv|harrcir|ddotseq|equivDD|backsim|demptyv|nsqsube|nsqsupe|Upsilon|nsubset|upsilon|minusdu|nsucceq|swarrow|nsupset|coloneq|searrow|boxplus|napprox|natural|asympeq|alefsym|congdot|nearrow|bigstar|diamond|supplus|tritime|LeftTee|nvinfin|triplus|NewLine|nvltrie|nvrtrie|nwarrow|nexists|Diamond|ruluhar|Implies|supmult|angzarr|suplarr|suphsub|questeq|because|digamma|Because|olcross|bemptyv|omicron|Omicron|rotimes|NoBreak|intprod|angrtvb|orderof|uwangle|suphsol|lesdoto|orslope|DownTee|realine|cudarrl|rdldhar|OverBar|supedot|lessdot|supdsub|topfork|succsim|rbrkslu|rbrksld|pertenk|cudarrr|isindot|planckh|lessgtr|pluscir|gesdoto|plussim|plustwo|lesssim|cularrp|rarrsim|Cayleys|notinva|notinvb|notinvc|UpArrow|Uparrow|uparrow|NotLess|dwangle|precsim|Product|curarrm|Cconint|dotplus|rarrbfs|ccupssm|Cedilla|cemptyv|notniva|quatint|frac35|frac38|frac45|frac56|frac58|frac78|tridot|xoplus|gacute|gammad|Gammad|lfisht|lfloor|bigcup|sqsupe|gbreve|Gbreve|lharul|sqsube|sqcups|Gcedil|apacir|llhard|lmidot|Lmidot|lmoust|andand|sqcaps|approx|Abreve|spades|circeq|tprime|divide|topcir|Assign|topbot|gesdot|divonx|xuplus|timesd|gesles|atilde|solbar|SOFTcy|loplus|timesb|lowast|lowbar|dlcorn|dlcrop|softcy|dollar|lparlt|thksim|lrhard|Atilde|lsaquo|smashp|bigvee|thinsp|wreath|bkarow|lsquor|lstrok|Lstrok|lthree|ltimes|ltlarr|DotDot|simdot|ltrPar|weierp|xsqcup|angmsd|sigmav|sigmaf|zeetrf|Zcaron|zcaron|mapsto|vsupne|thetav|cirmid|marker|mcomma|Zacute|vsubnE|there4|gtlPar|vsubne|bottom|gtrarr|SHCHcy|shchcy|midast|midcir|middot|minusb|minusd|gtrdot|bowtie|sfrown|mnplus|models|colone|seswar|Colone|mstpos|searhk|gtrsim|nacute|Nacute|boxbox|telrec|hairsp|Tcedil|nbumpe|scnsim|ncaron|Ncaron|ncedil|Ncedil|hamilt|Scedil|nearhk|hardcy|HARDcy|tcedil|Tcaron|commat|nequiv|nesear|tcaron|target|hearts|nexist|varrho|scedil|Scaron|scaron|hellip|Sacute|sacute|hercon|swnwar|compfn|rtimes|rthree|rsquor|rsaquo|zacute|wedgeq|homtht|barvee|barwed|Barwed|rpargt|horbar|conint|swarhk|roplus|nltrie|hslash|hstrok|Hstrok|rmoust|Conint|bprime|hybull|hyphen|iacute|Iacute|supsup|supsub|supsim|varphi|coprod|brvbar|agrave|Supset|supset|igrave|Igrave|notinE|Agrave|iiiint|iinfin|copysr|wedbar|Verbar|vangrt|becaus|incare|verbar|inodot|bullet|drcorn|intcal|drcrop|cularr|vellip|Utilde|bumpeq|cupcap|dstrok|Dstrok|CupCap|cupcup|cupdot|eacute|Eacute|supdot|iquest|easter|ecaron|Ecaron|ecolon|isinsv|utilde|itilde|Itilde|curarr|succeq|Bumpeq|cacute|ulcrop|nparsl|Cacute|nprcue|egrave|Egrave|nrarrc|nrarrw|subsup|subsub|nrtrie|jsercy|nsccue|Jsercy|kappav|kcedil|Kcedil|subsim|ulcorn|nsimeq|egsdot|veebar|kgreen|capand|elsdot|Subset|subset|curren|aacute|lacute|Lacute|emptyv|ntilde|Ntilde|lagran|lambda|Lambda|capcap|Ugrave|langle|subdot|emsp13|numero|emsp14|nvdash|nvDash|nVdash|nVDash|ugrave|ufisht|nvHarr|larrfs|nvlArr|larrhk|larrlp|larrpl|nvrArr|Udblac|nwarhk|larrtl|nwnear|oacute|Oacute|latail|lAtail|sstarf|lbrace|odblac|Odblac|lbrack|udblac|odsold|eparsl|lcaron|Lcaron|ograve|Ograve|lcedil|Lcedil|Aacute|ssmile|ssetmn|squarf|ldquor|capcup|ominus|cylcty|rharul|eqcirc|dagger|rfloor|rfisht|Dagger|daleth|equals|origof|capdot|equest|dcaron|Dcaron|rdquor|oslash|Oslash|otilde|Otilde|otimes|Otimes|urcrop|Ubreve|ubreve|Yacute|Uacute|uacute|Rcedil|rcedil|urcorn|parsim|Rcaron|Vdashl|rcaron|Tstrok|percnt|period|permil|Exists|yacute|rbrack|rbrace|phmmat|ccaron|Ccaron|planck|ccedil|plankv|tstrok|female|plusdo|plusdu|ffilig|plusmn|ffllig|Ccedil|rAtail|dfisht|bernou|ratail|Rarrtl|rarrtl|angsph|rarrpl|rarrlp|rarrhk|xwedge|xotime|forall|ForAll|Vvdash|vsupnE|preceq|bigcap|frac12|frac13|frac14|primes|rarrfs|prnsim|frac15|Square|frac16|square|lesdot|frac18|frac23|propto|prurel|rarrap|rangle|puncsp|frac25|Racute|qprime|racute|lesges|frac34|abreve|AElig|eqsim|utdot|setmn|urtri|Equal|Uring|seArr|uring|searr|dashv|Dashv|mumap|nabla|iogon|Iogon|sdote|sdotb|scsim|napid|napos|equiv|natur|Acirc|dblac|erarr|nbump|iprod|erDot|ucirc|awint|esdot|angrt|ncong|isinE|scnap|Scirc|scirc|ndash|isins|Ubrcy|nearr|neArr|isinv|nedot|ubrcy|acute|Ycirc|iukcy|Iukcy|xutri|nesim|caret|jcirc|Jcirc|caron|twixt|ddarr|sccue|exist|jmath|sbquo|ngeqq|angst|ccaps|lceil|ngsim|UpTee|delta|Delta|rtrif|nharr|nhArr|nhpar|rtrie|jukcy|Jukcy|kappa|rsquo|Kappa|nlarr|nlArr|TSHcy|rrarr|aogon|Aogon|fflig|xrarr|tshcy|ccirc|nleqq|filig|upsih|nless|dharl|nlsim|fjlig|ropar|nltri|dharr|robrk|roarr|fllig|fltns|roang|rnmid|subnE|subne|lAarr|trisb|Ccirc|acirc|ccups|blank|VDash|forkv|Vdash|langd|cedil|blk12|blk14|laquo|strns|diams|notin|vDash|larrb|blk34|block|disin|uplus|vdash|vBarv|aelig|starf|Wedge|check|xrArr|lates|lbarr|lBarr|notni|lbbrk|bcong|frasl|lbrke|frown|vrtri|vprop|vnsup|gamma|Gamma|wedge|xodot|bdquo|srarr|doteq|ldquo|boxdl|boxdL|gcirc|Gcirc|boxDl|boxDL|boxdr|boxdR|boxDr|TRADE|trade|rlhar|boxDR|vnsub|npart|vltri|rlarr|boxhd|boxhD|nprec|gescc|nrarr|nrArr|boxHd|boxHD|boxhu|boxhU|nrtri|boxHu|clubs|boxHU|times|colon|Colon|gimel|xlArr|Tilde|nsime|tilde|nsmid|nspar|THORN|thorn|xlarr|nsube|nsubE|thkap|xhArr|comma|nsucc|boxul|boxuL|nsupe|nsupE|gneqq|gnsim|boxUl|boxUL|grave|boxur|boxuR|boxUr|boxUR|lescc|angle|bepsi|boxvh|varpi|boxvH|numsp|Theta|gsime|gsiml|theta|boxVh|boxVH|boxvl|gtcir|gtdot|boxvL|boxVl|boxVL|crarr|cross|Cross|nvsim|boxvr|nwarr|nwArr|sqsup|dtdot|Uogon|lhard|lharu|dtrif|ocirc|Ocirc|lhblk|duarr|odash|sqsub|Hacek|sqcup|llarr|duhar|oelig|OElig|ofcir|boxvR|uogon|lltri|boxVr|csube|uuarr|ohbar|csupe|ctdot|olarr|olcir|harrw|oline|sqcap|omacr|Omacr|omega|Omega|boxVR|aleph|lneqq|lnsim|loang|loarr|rharu|lobrk|hcirc|operp|oplus|rhard|Hcirc|orarr|Union|order|ecirc|Ecirc|cuepr|szlig|cuesc|breve|reals|eDDot|Breve|hoarr|lopar|utrif|rdquo|Umacr|umacr|efDot|swArr|ultri|alpha|rceil|ovbar|swarr|Wcirc|wcirc|smtes|smile|bsemi|lrarr|aring|parsl|lrhar|bsime|uhblk|lrtri|cupor|Aring|uharr|uharl|slarr|rbrke|bsolb|lsime|rbbrk|RBarr|lsimg|phone|rBarr|rbarr|icirc|lsquo|Icirc|emacr|Emacr|ratio|simne|plusb|simlE|simgE|simeq|pluse|ltcir|ltdot|empty|xharr|xdtri|iexcl|Alpha|ltrie|rarrw|pound|ltrif|xcirc|bumpe|prcue|bumpE|asymp|amacr|cuvee|Sigma|sigma|iiint|udhar|iiota|ijlig|IJlig|supnE|imacr|Imacr|prime|Prime|image|prnap|eogon|Eogon|rarrc|mdash|mDDot|cuwed|imath|supne|imped|Amacr|udarr|prsim|micro|rarrb|cwint|raquo|infin|eplus|range|rangd|Ucirc|radic|minus|amalg|veeeq|rAarr|epsiv|ycirc|quest|sharp|quot|zwnj|Qscr|race|qscr|Qopf|qopf|qint|rang|Rang|Zscr|zscr|Zopf|zopf|rarr|rArr|Rarr|Pscr|pscr|prop|prod|prnE|prec|ZHcy|zhcy|prap|Zeta|zeta|Popf|popf|Zdot|plus|zdot|Yuml|yuml|phiv|YUcy|yucy|Yscr|yscr|perp|Yopf|yopf|part|para|YIcy|Ouml|rcub|yicy|YAcy|rdca|ouml|osol|Oscr|rdsh|yacy|real|oscr|xvee|andd|rect|andv|Xscr|oror|ordm|ordf|xscr|ange|aopf|Aopf|rHar|Xopf|opar|Oopf|xopf|xnis|rhov|oopf|omid|xmap|oint|apid|apos|ogon|ascr|Ascr|odot|odiv|xcup|xcap|ocir|oast|nvlt|nvle|nvgt|nvge|nvap|Wscr|wscr|auml|ntlg|ntgl|nsup|nsub|nsim|Nscr|nscr|nsce|Wopf|ring|npre|wopf|npar|Auml|Barv|bbrk|Nopf|nopf|nmid|nLtv|beta|ropf|Ropf|Beta|beth|nles|rpar|nleq|bnot|bNot|nldr|NJcy|rscr|Rscr|Vscr|vscr|rsqb|njcy|bopf|nisd|Bopf|rtri|Vopf|nGtv|ngtr|vopf|boxh|boxH|boxv|nges|ngeq|boxV|bscr|scap|Bscr|bsim|Vert|vert|bsol|bull|bump|caps|cdot|ncup|scnE|ncap|nbsp|napE|Cdot|cent|sdot|Vbar|nang|vBar|chcy|Mscr|mscr|sect|semi|CHcy|Mopf|mopf|sext|circ|cire|mldr|mlcp|cirE|comp|shcy|SHcy|vArr|varr|cong|copf|Copf|copy|COPY|malt|male|macr|lvnE|cscr|ltri|sime|ltcc|simg|Cscr|siml|csub|Uuml|lsqb|lsim|uuml|csup|Lscr|lscr|utri|smid|lpar|cups|smte|lozf|darr|Lopf|Uscr|solb|lopf|sopf|Sopf|lneq|uscr|spar|dArr|lnap|Darr|dash|Sqrt|LJcy|ljcy|lHar|dHar|Upsi|upsi|diam|lesg|djcy|DJcy|leqq|dopf|Dopf|dscr|Dscr|dscy|ldsh|ldca|squf|DScy|sscr|Sscr|dsol|lcub|late|star|Star|Uopf|Larr|lArr|larr|uopf|dtri|dzcy|sube|subE|Lang|lang|Kscr|kscr|Kopf|kopf|KJcy|kjcy|KHcy|khcy|DZcy|ecir|edot|eDot|Jscr|jscr|succ|Jopf|jopf|Edot|uHar|emsp|ensp|Iuml|iuml|eopf|isin|Iscr|iscr|Eopf|epar|sung|epsi|escr|sup1|sup2|sup3|Iota|iota|supe|supE|Iopf|iopf|IOcy|iocy|Escr|esim|Esim|imof|Uarr|QUOT|uArr|uarr|euml|IEcy|iecy|Idot|Euml|euro|excl|Hscr|hscr|Hopf|hopf|TScy|tscy|Tscr|hbar|tscr|flat|tbrk|fnof|hArr|harr|half|fopf|Fopf|tdot|gvnE|fork|trie|gtcc|fscr|Fscr|gdot|gsim|Gscr|gscr|Gopf|gopf|gneq|Gdot|tosa|gnap|Topf|topf|geqq|toea|GJcy|gjcy|tint|gesl|mid|Sfr|ggg|top|ges|gla|glE|glj|geq|gne|gEl|gel|gnE|Gcy|gcy|gap|Tfr|tfr|Tcy|tcy|Hat|Tau|Ffr|tau|Tab|hfr|Hfr|ffr|Fcy|fcy|icy|Icy|iff|ETH|eth|ifr|Ifr|Eta|eta|int|Int|Sup|sup|ucy|Ucy|Sum|sum|jcy|ENG|ufr|Ufr|eng|Jcy|jfr|els|ell|egs|Efr|efr|Jfr|uml|kcy|Kcy|Ecy|ecy|kfr|Kfr|lap|Sub|sub|lat|lcy|Lcy|leg|Dot|dot|lEg|leq|les|squ|div|die|lfr|Lfr|lgE|Dfr|dfr|Del|deg|Dcy|dcy|lne|lnE|sol|loz|smt|Cup|lrm|cup|lsh|Lsh|sim|shy|map|Map|mcy|Mcy|mfr|Mfr|mho|gfr|Gfr|sfr|cir|Chi|chi|nap|Cfr|vcy|Vcy|cfr|Scy|scy|ncy|Ncy|vee|Vee|Cap|cap|nfr|scE|sce|Nfr|nge|ngE|nGg|vfr|Vfr|ngt|bot|nGt|nis|niv|Rsh|rsh|nle|nlE|bne|Bfr|bfr|nLl|nlt|nLt|Bcy|bcy|not|Not|rlm|wfr|Wfr|npr|nsc|num|ocy|ast|Ocy|ofr|xfr|Xfr|Ofr|ogt|ohm|apE|olt|Rho|ape|rho|Rfr|rfr|ord|REG|ang|reg|orv|And|and|AMP|Rcy|amp|Afr|ycy|Ycy|yen|yfr|Yfr|rcy|par|pcy|Pcy|pfr|Pfr|phi|Phi|afr|Acy|acy|zcy|Zcy|piv|acE|acd|zfr|Zfr|pre|prE|psi|Psi|qfr|Qfr|zwj|Or|ge|Gg|gt|gg|el|oS|lt|Lt|LT|Re|lg|gl|eg|ne|Im|it|le|DD|wp|wr|nu|Nu|dd|lE|Sc|sc|pi|Pi|ee|af|ll|Ll|rx|gE|xi|pm|Xi|ic|pr|Pr|in|ni|mp|mu|ac|Mu|or|ap|Gt|GT|ii);|&(Aacute|Agrave|Atilde|Ccedil|Eacute|Egrave|Iacute|Igrave|Ntilde|Oacute|Ograve|Oslash|Otilde|Uacute|Ugrave|Yacute|aacute|agrave|atilde|brvbar|ccedil|curren|divide|eacute|egrave|frac12|frac14|frac34|iacute|igrave|iquest|middot|ntilde|oacute|ograve|oslash|otilde|plusmn|uacute|ugrave|yacute|AElig|Acirc|Aring|Ecirc|Icirc|Ocirc|THORN|Ucirc|acirc|acute|aelig|aring|cedil|ecirc|icirc|iexcl|laquo|micro|ocirc|pound|raquo|szlig|thorn|times|ucirc|Auml|COPY|Euml|Iuml|Ouml|QUOT|Uuml|auml|cent|copy|euml|iuml|macr|nbsp|ordf|ordm|ouml|para|quot|sect|sup1|sup2|sup3|uuml|yuml|AMP|ETH|REG|amp|deg|eth|not|reg|shy|uml|yen|GT|LT|gt|lt)(?!;)([=a-zA-Z0-9]?)|&#([0-9]+)(;?)|&#[xX]([a-fA-F0-9]+)(;?)|&([0-9a-zA-Z]+)/g;
        var decodeMap = { "aacute": "á", "Aacute": "Á", "abreve": "ă", "Abreve": "Ă", "ac": "∾", "acd": "∿", "acE": "∾̳", "acirc": "â", "Acirc": "Â", "acute": "´", "acy": "а", "Acy": "А", "aelig": "æ", "AElig": "Æ", "af": "⁡", "afr": "𝔞", "Afr": "𝔄", "agrave": "à", "Agrave": "À", "alefsym": "ℵ", "aleph": "ℵ", "alpha": "α", "Alpha": "Α", "amacr": "ā", "Amacr": "Ā", "amalg": "⨿", "amp": "&", "AMP": "&", "and": "∧", "And": "⩓", "andand": "⩕", "andd": "⩜", "andslope": "⩘", "andv": "⩚", "ang": "∠", "ange": "⦤", "angle": "∠", "angmsd": "∡", "angmsdaa": "⦨", "angmsdab": "⦩", "angmsdac": "⦪", "angmsdad": "⦫", "angmsdae": "⦬", "angmsdaf": "⦭", "angmsdag": "⦮", "angmsdah": "⦯", "angrt": "∟", "angrtvb": "⊾", "angrtvbd": "⦝", "angsph": "∢", "angst": "Å", "angzarr": "⍼", "aogon": "ą", "Aogon": "Ą", "aopf": "𝕒", "Aopf": "𝔸", "ap": "≈", "apacir": "⩯", "ape": "≊", "apE": "⩰", "apid": "≋", "apos": "'", "ApplyFunction": "⁡", "approx": "≈", "approxeq": "≊", "aring": "å", "Aring": "Å", "ascr": "𝒶", "Ascr": "𝒜", "Assign": "≔", "ast": "*", "asymp": "≈", "asympeq": "≍", "atilde": "ã", "Atilde": "Ã", "auml": "ä", "Auml": "Ä", "awconint": "∳", "awint": "⨑", "backcong": "≌", "backepsilon": "϶", "backprime": "‵", "backsim": "∽", "backsimeq": "⋍", "Backslash": "∖", "Barv": "⫧", "barvee": "⊽", "barwed": "⌅", "Barwed": "⌆", "barwedge": "⌅", "bbrk": "⎵", "bbrktbrk": "⎶", "bcong": "≌", "bcy": "б", "Bcy": "Б", "bdquo": "„", "becaus": "∵", "because": "∵", "Because": "∵", "bemptyv": "⦰", "bepsi": "϶", "bernou": "ℬ", "Bernoullis": "ℬ", "beta": "β", "Beta": "Β", "beth": "ℶ", "between": "≬", "bfr": "𝔟", "Bfr": "𝔅", "bigcap": "⋂", "bigcirc": "◯", "bigcup": "⋃", "bigodot": "⨀", "bigoplus": "⨁", "bigotimes": "⨂", "bigsqcup": "⨆", "bigstar": "★", "bigtriangledown": "▽", "bigtriangleup": "△", "biguplus": "⨄", "bigvee": "⋁", "bigwedge": "⋀", "bkarow": "⤍", "blacklozenge": "⧫", "blacksquare": "▪", "blacktriangle": "▴", "blacktriangledown": "▾", "blacktriangleleft": "◂", "blacktriangleright": "▸", "blank": "␣", "blk12": "▒", "blk14": "░", "blk34": "▓", "block": "█", "bne": "=⃥", "bnequiv": "≡⃥", "bnot": "⌐", "bNot": "⫭", "bopf": "𝕓", "Bopf": "𝔹", "bot": "⊥", "bottom": "⊥", "bowtie": "⋈", "boxbox": "⧉", "boxdl": "┐", "boxdL": "╕", "boxDl": "╖", "boxDL": "╗", "boxdr": "┌", "boxdR": "╒", "boxDr": "╓", "boxDR": "╔", "boxh": "─", "boxH": "═", "boxhd": "┬", "boxhD": "╥", "boxHd": "╤", "boxHD": "╦", "boxhu": "┴", "boxhU": "╨", "boxHu": "╧", "boxHU": "╩", "boxminus": "⊟", "boxplus": "⊞", "boxtimes": "⊠", "boxul": "┘", "boxuL": "╛", "boxUl": "╜", "boxUL": "╝", "boxur": "└", "boxuR": "╘", "boxUr": "╙", "boxUR": "╚", "boxv": "│", "boxV": "║", "boxvh": "┼", "boxvH": "╪", "boxVh": "╫", "boxVH": "╬", "boxvl": "┤", "boxvL": "╡", "boxVl": "╢", "boxVL": "╣", "boxvr": "├", "boxvR": "╞", "boxVr": "╟", "boxVR": "╠", "bprime": "‵", "breve": "˘", "Breve": "˘", "brvbar": "¦", "bscr": "𝒷", "Bscr": "ℬ", "bsemi": "⁏", "bsim": "∽", "bsime": "⋍", "bsol": "\\", "bsolb": "⧅", "bsolhsub": "⟈", "bull": "•", "bullet": "•", "bump": "≎", "bumpe": "≏", "bumpE": "⪮", "bumpeq": "≏", "Bumpeq": "≎", "cacute": "ć", "Cacute": "Ć", "cap": "∩", "Cap": "⋒", "capand": "⩄", "capbrcup": "⩉", "capcap": "⩋", "capcup": "⩇", "capdot": "⩀", "CapitalDifferentialD": "ⅅ", "caps": "∩︀", "caret": "⁁", "caron": "ˇ", "Cayleys": "ℭ", "ccaps": "⩍", "ccaron": "č", "Ccaron": "Č", "ccedil": "ç", "Ccedil": "Ç", "ccirc": "ĉ", "Ccirc": "Ĉ", "Cconint": "∰", "ccups": "⩌", "ccupssm": "⩐", "cdot": "ċ", "Cdot": "Ċ", "cedil": "¸", "Cedilla": "¸", "cemptyv": "⦲", "cent": "¢", "centerdot": "·", "CenterDot": "·", "cfr": "𝔠", "Cfr": "ℭ", "chcy": "ч", "CHcy": "Ч", "check": "✓", "checkmark": "✓", "chi": "χ", "Chi": "Χ", "cir": "○", "circ": "ˆ", "circeq": "≗", "circlearrowleft": "↺", "circlearrowright": "↻", "circledast": "⊛", "circledcirc": "⊚", "circleddash": "⊝", "CircleDot": "⊙", "circledR": "®", "circledS": "Ⓢ", "CircleMinus": "⊖", "CirclePlus": "⊕", "CircleTimes": "⊗", "cire": "≗", "cirE": "⧃", "cirfnint": "⨐", "cirmid": "⫯", "cirscir": "⧂", "ClockwiseContourIntegral": "∲", "CloseCurlyDoubleQuote": "”", "CloseCurlyQuote": "’", "clubs": "♣", "clubsuit": "♣", "colon": ":", "Colon": "∷", "colone": "≔", "Colone": "⩴", "coloneq": "≔", "comma": ",", "commat": "@", "comp": "∁", "compfn": "∘", "complement": "∁", "complexes": "ℂ", "cong": "≅", "congdot": "⩭", "Congruent": "≡", "conint": "∮", "Conint": "∯", "ContourIntegral": "∮", "copf": "𝕔", "Copf": "ℂ", "coprod": "∐", "Coproduct": "∐", "copy": "©", "COPY": "©", "copysr": "℗", "CounterClockwiseContourIntegral": "∳", "crarr": "↵", "cross": "✗", "Cross": "⨯", "cscr": "𝒸", "Cscr": "𝒞", "csub": "⫏", "csube": "⫑", "csup": "⫐", "csupe": "⫒", "ctdot": "⋯", "cudarrl": "⤸", "cudarrr": "⤵", "cuepr": "⋞", "cuesc": "⋟", "cularr": "↶", "cularrp": "⤽", "cup": "∪", "Cup": "⋓", "cupbrcap": "⩈", "cupcap": "⩆", "CupCap": "≍", "cupcup": "⩊", "cupdot": "⊍", "cupor": "⩅", "cups": "∪︀", "curarr": "↷", "curarrm": "⤼", "curlyeqprec": "⋞", "curlyeqsucc": "⋟", "curlyvee": "⋎", "curlywedge": "⋏", "curren": "¤", "curvearrowleft": "↶", "curvearrowright": "↷", "cuvee": "⋎", "cuwed": "⋏", "cwconint": "∲", "cwint": "∱", "cylcty": "⌭", "dagger": "†", "Dagger": "‡", "daleth": "ℸ", "darr": "↓", "dArr": "⇓", "Darr": "↡", "dash": "‐", "dashv": "⊣", "Dashv": "⫤", "dbkarow": "⤏", "dblac": "˝", "dcaron": "ď", "Dcaron": "Ď", "dcy": "д", "Dcy": "Д", "dd": "ⅆ", "DD": "ⅅ", "ddagger": "‡", "ddarr": "⇊", "DDotrahd": "⤑", "ddotseq": "⩷", "deg": "°", "Del": "∇", "delta": "δ", "Delta": "Δ", "demptyv": "⦱", "dfisht": "⥿", "dfr": "𝔡", "Dfr": "𝔇", "dHar": "⥥", "dharl": "⇃", "dharr": "⇂", "DiacriticalAcute": "´", "DiacriticalDot": "˙", "DiacriticalDoubleAcute": "˝", "DiacriticalGrave": "`", "DiacriticalTilde": "˜", "diam": "⋄", "diamond": "⋄", "Diamond": "⋄", "diamondsuit": "♦", "diams": "♦", "die": "¨", "DifferentialD": "ⅆ", "digamma": "ϝ", "disin": "⋲", "div": "÷", "divide": "÷", "divideontimes": "⋇", "divonx": "⋇", "djcy": "ђ", "DJcy": "Ђ", "dlcorn": "⌞", "dlcrop": "⌍", "dollar": "$", "dopf": "𝕕", "Dopf": "𝔻", "dot": "˙", "Dot": "¨", "DotDot": "⃜", "doteq": "≐", "doteqdot": "≑", "DotEqual": "≐", "dotminus": "∸", "dotplus": "∔", "dotsquare": "⊡", "doublebarwedge": "⌆", "DoubleContourIntegral": "∯", "DoubleDot": "¨", "DoubleDownArrow": "⇓", "DoubleLeftArrow": "⇐", "DoubleLeftRightArrow": "⇔", "DoubleLeftTee": "⫤", "DoubleLongLeftArrow": "⟸", "DoubleLongLeftRightArrow": "⟺", "DoubleLongRightArrow": "⟹", "DoubleRightArrow": "⇒", "DoubleRightTee": "⊨", "DoubleUpArrow": "⇑", "DoubleUpDownArrow": "⇕", "DoubleVerticalBar": "∥", "downarrow": "↓", "Downarrow": "⇓", "DownArrow": "↓", "DownArrowBar": "⤓", "DownArrowUpArrow": "⇵", "DownBreve": "̑", "downdownarrows": "⇊", "downharpoonleft": "⇃", "downharpoonright": "⇂", "DownLeftRightVector": "⥐", "DownLeftTeeVector": "⥞", "DownLeftVector": "↽", "DownLeftVectorBar": "⥖", "DownRightTeeVector": "⥟", "DownRightVector": "⇁", "DownRightVectorBar": "⥗", "DownTee": "⊤", "DownTeeArrow": "↧", "drbkarow": "⤐", "drcorn": "⌟", "drcrop": "⌌", "dscr": "𝒹", "Dscr": "𝒟", "dscy": "ѕ", "DScy": "Ѕ", "dsol": "⧶", "dstrok": "đ", "Dstrok": "Đ", "dtdot": "⋱", "dtri": "▿", "dtrif": "▾", "duarr": "⇵", "duhar": "⥯", "dwangle": "⦦", "dzcy": "џ", "DZcy": "Џ", "dzigrarr": "⟿", "eacute": "é", "Eacute": "É", "easter": "⩮", "ecaron": "ě", "Ecaron": "Ě", "ecir": "≖", "ecirc": "ê", "Ecirc": "Ê", "ecolon": "≕", "ecy": "э", "Ecy": "Э", "eDDot": "⩷", "edot": "ė", "eDot": "≑", "Edot": "Ė", "ee": "ⅇ", "efDot": "≒", "efr": "𝔢", "Efr": "𝔈", "eg": "⪚", "egrave": "è", "Egrave": "È", "egs": "⪖", "egsdot": "⪘", "el": "⪙", "Element": "∈", "elinters": "⏧", "ell": "ℓ", "els": "⪕", "elsdot": "⪗", "emacr": "ē", "Emacr": "Ē", "empty": "∅", "emptyset": "∅", "EmptySmallSquare": "◻", "emptyv": "∅", "EmptyVerySmallSquare": "▫", "emsp": " ", "emsp13": " ", "emsp14": " ", "eng": "ŋ", "ENG": "Ŋ", "ensp": " ", "eogon": "ę", "Eogon": "Ę", "eopf": "𝕖", "Eopf": "𝔼", "epar": "⋕", "eparsl": "⧣", "eplus": "⩱", "epsi": "ε", "epsilon": "ε", "Epsilon": "Ε", "epsiv": "ϵ", "eqcirc": "≖", "eqcolon": "≕", "eqsim": "≂", "eqslantgtr": "⪖", "eqslantless": "⪕", "Equal": "⩵", "equals": "=", "EqualTilde": "≂", "equest": "≟", "Equilibrium": "⇌", "equiv": "≡", "equivDD": "⩸", "eqvparsl": "⧥", "erarr": "⥱", "erDot": "≓", "escr": "ℯ", "Escr": "ℰ", "esdot": "≐", "esim": "≂", "Esim": "⩳", "eta": "η", "Eta": "Η", "eth": "ð", "ETH": "Ð", "euml": "ë", "Euml": "Ë", "euro": "€", "excl": "!", "exist": "∃", "Exists": "∃", "expectation": "ℰ", "exponentiale": "ⅇ", "ExponentialE": "ⅇ", "fallingdotseq": "≒", "fcy": "ф", "Fcy": "Ф", "female": "♀", "ffilig": "ﬃ", "fflig": "ﬀ", "ffllig": "ﬄ", "ffr": "𝔣", "Ffr": "𝔉", "filig": "ﬁ", "FilledSmallSquare": "◼", "FilledVerySmallSquare": "▪", "fjlig": "fj", "flat": "♭", "fllig": "ﬂ", "fltns": "▱", "fnof": "ƒ", "fopf": "𝕗", "Fopf": "𝔽", "forall": "∀", "ForAll": "∀", "fork": "⋔", "forkv": "⫙", "Fouriertrf": "ℱ", "fpartint": "⨍", "frac12": "½", "frac13": "⅓", "frac14": "¼", "frac15": "⅕", "frac16": "⅙", "frac18": "⅛", "frac23": "⅔", "frac25": "⅖", "frac34": "¾", "frac35": "⅗", "frac38": "⅜", "frac45": "⅘", "frac56": "⅚", "frac58": "⅝", "frac78": "⅞", "frasl": "⁄", "frown": "⌢", "fscr": "𝒻", "Fscr": "ℱ", "gacute": "ǵ", "gamma": "γ", "Gamma": "Γ", "gammad": "ϝ", "Gammad": "Ϝ", "gap": "⪆", "gbreve": "ğ", "Gbreve": "Ğ", "Gcedil": "Ģ", "gcirc": "ĝ", "Gcirc": "Ĝ", "gcy": "г", "Gcy": "Г", "gdot": "ġ", "Gdot": "Ġ", "ge": "≥", "gE": "≧", "gel": "⋛", "gEl": "⪌", "geq": "≥", "geqq": "≧", "geqslant": "⩾", "ges": "⩾", "gescc": "⪩", "gesdot": "⪀", "gesdoto": "⪂", "gesdotol": "⪄", "gesl": "⋛︀", "gesles": "⪔", "gfr": "𝔤", "Gfr": "𝔊", "gg": "≫", "Gg": "⋙", "ggg": "⋙", "gimel": "ℷ", "gjcy": "ѓ", "GJcy": "Ѓ", "gl": "≷", "gla": "⪥", "glE": "⪒", "glj": "⪤", "gnap": "⪊", "gnapprox": "⪊", "gne": "⪈", "gnE": "≩", "gneq": "⪈", "gneqq": "≩", "gnsim": "⋧", "gopf": "𝕘", "Gopf": "𝔾", "grave": "`", "GreaterEqual": "≥", "GreaterEqualLess": "⋛", "GreaterFullEqual": "≧", "GreaterGreater": "⪢", "GreaterLess": "≷", "GreaterSlantEqual": "⩾", "GreaterTilde": "≳", "gscr": "ℊ", "Gscr": "𝒢", "gsim": "≳", "gsime": "⪎", "gsiml": "⪐", "gt": ">", "Gt": "≫", "GT": ">", "gtcc": "⪧", "gtcir": "⩺", "gtdot": "⋗", "gtlPar": "⦕", "gtquest": "⩼", "gtrapprox": "⪆", "gtrarr": "⥸", "gtrdot": "⋗", "gtreqless": "⋛", "gtreqqless": "⪌", "gtrless": "≷", "gtrsim": "≳", "gvertneqq": "≩︀", "gvnE": "≩︀", "Hacek": "ˇ", "hairsp": " ", "half": "½", "hamilt": "ℋ", "hardcy": "ъ", "HARDcy": "Ъ", "harr": "↔", "hArr": "⇔", "harrcir": "⥈", "harrw": "↭", "Hat": "^", "hbar": "ℏ", "hcirc": "ĥ", "Hcirc": "Ĥ", "hearts": "♥", "heartsuit": "♥", "hellip": "…", "hercon": "⊹", "hfr": "𝔥", "Hfr": "ℌ", "HilbertSpace": "ℋ", "hksearow": "⤥", "hkswarow": "⤦", "hoarr": "⇿", "homtht": "∻", "hookleftarrow": "↩", "hookrightarrow": "↪", "hopf": "𝕙", "Hopf": "ℍ", "horbar": "―", "HorizontalLine": "─", "hscr": "𝒽", "Hscr": "ℋ", "hslash": "ℏ", "hstrok": "ħ", "Hstrok": "Ħ", "HumpDownHump": "≎", "HumpEqual": "≏", "hybull": "⁃", "hyphen": "‐", "iacute": "í", "Iacute": "Í", "ic": "⁣", "icirc": "î", "Icirc": "Î", "icy": "и", "Icy": "И", "Idot": "İ", "iecy": "е", "IEcy": "Е", "iexcl": "¡", "iff": "⇔", "ifr": "𝔦", "Ifr": "ℑ", "igrave": "ì", "Igrave": "Ì", "ii": "ⅈ", "iiiint": "⨌", "iiint": "∭", "iinfin": "⧜", "iiota": "℩", "ijlig": "ĳ", "IJlig": "Ĳ", "Im": "ℑ", "imacr": "ī", "Imacr": "Ī", "image": "ℑ", "ImaginaryI": "ⅈ", "imagline": "ℐ", "imagpart": "ℑ", "imath": "ı", "imof": "⊷", "imped": "Ƶ", "Implies": "⇒", "in": "∈", "incare": "℅", "infin": "∞", "infintie": "⧝", "inodot": "ı", "int": "∫", "Int": "∬", "intcal": "⊺", "integers": "ℤ", "Integral": "∫", "intercal": "⊺", "Intersection": "⋂", "intlarhk": "⨗", "intprod": "⨼", "InvisibleComma": "⁣", "InvisibleTimes": "⁢", "iocy": "ё", "IOcy": "Ё", "iogon": "į", "Iogon": "Į", "iopf": "𝕚", "Iopf": "𝕀", "iota": "ι", "Iota": "Ι", "iprod": "⨼", "iquest": "¿", "iscr": "𝒾", "Iscr": "ℐ", "isin": "∈", "isindot": "⋵", "isinE": "⋹", "isins": "⋴", "isinsv": "⋳", "isinv": "∈", "it": "⁢", "itilde": "ĩ", "Itilde": "Ĩ", "iukcy": "і", "Iukcy": "І", "iuml": "ï", "Iuml": "Ï", "jcirc": "ĵ", "Jcirc": "Ĵ", "jcy": "й", "Jcy": "Й", "jfr": "𝔧", "Jfr": "𝔍", "jmath": "ȷ", "jopf": "𝕛", "Jopf": "𝕁", "jscr": "𝒿", "Jscr": "𝒥", "jsercy": "ј", "Jsercy": "Ј", "jukcy": "є", "Jukcy": "Є", "kappa": "κ", "Kappa": "Κ", "kappav": "ϰ", "kcedil": "ķ", "Kcedil": "Ķ", "kcy": "к", "Kcy": "К", "kfr": "𝔨", "Kfr": "𝔎", "kgreen": "ĸ", "khcy": "х", "KHcy": "Х", "kjcy": "ќ", "KJcy": "Ќ", "kopf": "𝕜", "Kopf": "𝕂", "kscr": "𝓀", "Kscr": "𝒦", "lAarr": "⇚", "lacute": "ĺ", "Lacute": "Ĺ", "laemptyv": "⦴", "lagran": "ℒ", "lambda": "λ", "Lambda": "Λ", "lang": "⟨", "Lang": "⟪", "langd": "⦑", "langle": "⟨", "lap": "⪅", "Laplacetrf": "ℒ", "laquo": "«", "larr": "←", "lArr": "⇐", "Larr": "↞", "larrb": "⇤", "larrbfs": "⤟", "larrfs": "⤝", "larrhk": "↩", "larrlp": "↫", "larrpl": "⤹", "larrsim": "⥳", "larrtl": "↢", "lat": "⪫", "latail": "⤙", "lAtail": "⤛", "late": "⪭", "lates": "⪭︀", "lbarr": "⤌", "lBarr": "⤎", "lbbrk": "❲", "lbrace": "{", "lbrack": "[", "lbrke": "⦋", "lbrksld": "⦏", "lbrkslu": "⦍", "lcaron": "ľ", "Lcaron": "Ľ", "lcedil": "ļ", "Lcedil": "Ļ", "lceil": "⌈", "lcub": "{", "lcy": "л", "Lcy": "Л", "ldca": "⤶", "ldquo": "“", "ldquor": "„", "ldrdhar": "⥧", "ldrushar": "⥋", "ldsh": "↲", "le": "≤", "lE": "≦", "LeftAngleBracket": "⟨", "leftarrow": "←", "Leftarrow": "⇐", "LeftArrow": "←", "LeftArrowBar": "⇤", "LeftArrowRightArrow": "⇆", "leftarrowtail": "↢", "LeftCeiling": "⌈", "LeftDoubleBracket": "⟦", "LeftDownTeeVector": "⥡", "LeftDownVector": "⇃", "LeftDownVectorBar": "⥙", "LeftFloor": "⌊", "leftharpoondown": "↽", "leftharpoonup": "↼", "leftleftarrows": "⇇", "leftrightarrow": "↔", "Leftrightarrow": "⇔", "LeftRightArrow": "↔", "leftrightarrows": "⇆", "leftrightharpoons": "⇋", "leftrightsquigarrow": "↭", "LeftRightVector": "⥎", "LeftTee": "⊣", "LeftTeeArrow": "↤", "LeftTeeVector": "⥚", "leftthreetimes": "⋋", "LeftTriangle": "⊲", "LeftTriangleBar": "⧏", "LeftTriangleEqual": "⊴", "LeftUpDownVector": "⥑", "LeftUpTeeVector": "⥠", "LeftUpVector": "↿", "LeftUpVectorBar": "⥘", "LeftVector": "↼", "LeftVectorBar": "⥒", "leg": "⋚", "lEg": "⪋", "leq": "≤", "leqq": "≦", "leqslant": "⩽", "les": "⩽", "lescc": "⪨", "lesdot": "⩿", "lesdoto": "⪁", "lesdotor": "⪃", "lesg": "⋚︀", "lesges": "⪓", "lessapprox": "⪅", "lessdot": "⋖", "lesseqgtr": "⋚", "lesseqqgtr": "⪋", "LessEqualGreater": "⋚", "LessFullEqual": "≦", "LessGreater": "≶", "lessgtr": "≶", "LessLess": "⪡", "lesssim": "≲", "LessSlantEqual": "⩽", "LessTilde": "≲", "lfisht": "⥼", "lfloor": "⌊", "lfr": "𝔩", "Lfr": "𝔏", "lg": "≶", "lgE": "⪑", "lHar": "⥢", "lhard": "↽", "lharu": "↼", "lharul": "⥪", "lhblk": "▄", "ljcy": "љ", "LJcy": "Љ", "ll": "≪", "Ll": "⋘", "llarr": "⇇", "llcorner": "⌞", "Lleftarrow": "⇚", "llhard": "⥫", "lltri": "◺", "lmidot": "ŀ", "Lmidot": "Ŀ", "lmoust": "⎰", "lmoustache": "⎰", "lnap": "⪉", "lnapprox": "⪉", "lne": "⪇", "lnE": "≨", "lneq": "⪇", "lneqq": "≨", "lnsim": "⋦", "loang": "⟬", "loarr": "⇽", "lobrk": "⟦", "longleftarrow": "⟵", "Longleftarrow": "⟸", "LongLeftArrow": "⟵", "longleftrightarrow": "⟷", "Longleftrightarrow": "⟺", "LongLeftRightArrow": "⟷", "longmapsto": "⟼", "longrightarrow": "⟶", "Longrightarrow": "⟹", "LongRightArrow": "⟶", "looparrowleft": "↫", "looparrowright": "↬", "lopar": "⦅", "lopf": "𝕝", "Lopf": "𝕃", "loplus": "⨭", "lotimes": "⨴", "lowast": "∗", "lowbar": "_", "LowerLeftArrow": "↙", "LowerRightArrow": "↘", "loz": "◊", "lozenge": "◊", "lozf": "⧫", "lpar": "(", "lparlt": "⦓", "lrarr": "⇆", "lrcorner": "⌟", "lrhar": "⇋", "lrhard": "⥭", "lrm": "‎", "lrtri": "⊿", "lsaquo": "‹", "lscr": "𝓁", "Lscr": "ℒ", "lsh": "↰", "Lsh": "↰", "lsim": "≲", "lsime": "⪍", "lsimg": "⪏", "lsqb": "[", "lsquo": "‘", "lsquor": "‚", "lstrok": "ł", "Lstrok": "Ł", "lt": "<", "Lt": "≪", "LT": "<", "ltcc": "⪦", "ltcir": "⩹", "ltdot": "⋖", "lthree": "⋋", "ltimes": "⋉", "ltlarr": "⥶", "ltquest": "⩻", "ltri": "◃", "ltrie": "⊴", "ltrif": "◂", "ltrPar": "⦖", "lurdshar": "⥊", "luruhar": "⥦", "lvertneqq": "≨︀", "lvnE": "≨︀", "macr": "¯", "male": "♂", "malt": "✠", "maltese": "✠", "map": "↦", "Map": "⤅", "mapsto": "↦", "mapstodown": "↧", "mapstoleft": "↤", "mapstoup": "↥", "marker": "▮", "mcomma": "⨩", "mcy": "м", "Mcy": "М", "mdash": "—", "mDDot": "∺", "measuredangle": "∡", "MediumSpace": " ", "Mellintrf": "ℳ", "mfr": "𝔪", "Mfr": "𝔐", "mho": "℧", "micro": "µ", "mid": "∣", "midast": "*", "midcir": "⫰", "middot": "·", "minus": "−", "minusb": "⊟", "minusd": "∸", "minusdu": "⨪", "MinusPlus": "∓", "mlcp": "⫛", "mldr": "…", "mnplus": "∓", "models": "⊧", "mopf": "𝕞", "Mopf": "𝕄", "mp": "∓", "mscr": "𝓂", "Mscr": "ℳ", "mstpos": "∾", "mu": "μ", "Mu": "Μ", "multimap": "⊸", "mumap": "⊸", "nabla": "∇", "nacute": "ń", "Nacute": "Ń", "nang": "∠⃒", "nap": "≉", "napE": "⩰̸", "napid": "≋̸", "napos": "ŉ", "napprox": "≉", "natur": "♮", "natural": "♮", "naturals": "ℕ", "nbsp": " ", "nbump": "≎̸", "nbumpe": "≏̸", "ncap": "⩃", "ncaron": "ň", "Ncaron": "Ň", "ncedil": "ņ", "Ncedil": "Ņ", "ncong": "≇", "ncongdot": "⩭̸", "ncup": "⩂", "ncy": "н", "Ncy": "Н", "ndash": "–", "ne": "≠", "nearhk": "⤤", "nearr": "↗", "neArr": "⇗", "nearrow": "↗", "nedot": "≐̸", "NegativeMediumSpace": "​", "NegativeThickSpace": "​", "NegativeThinSpace": "​", "NegativeVeryThinSpace": "​", "nequiv": "≢", "nesear": "⤨", "nesim": "≂̸", "NestedGreaterGreater": "≫", "NestedLessLess": "≪", "NewLine": "\n", "nexist": "∄", "nexists": "∄", "nfr": "𝔫", "Nfr": "𝔑", "nge": "≱", "ngE": "≧̸", "ngeq": "≱", "ngeqq": "≧̸", "ngeqslant": "⩾̸", "nges": "⩾̸", "nGg": "⋙̸", "ngsim": "≵", "ngt": "≯", "nGt": "≫⃒", "ngtr": "≯", "nGtv": "≫̸", "nharr": "↮", "nhArr": "⇎", "nhpar": "⫲", "ni": "∋", "nis": "⋼", "nisd": "⋺", "niv": "∋", "njcy": "њ", "NJcy": "Њ", "nlarr": "↚", "nlArr": "⇍", "nldr": "‥", "nle": "≰", "nlE": "≦̸", "nleftarrow": "↚", "nLeftarrow": "⇍", "nleftrightarrow": "↮", "nLeftrightarrow": "⇎", "nleq": "≰", "nleqq": "≦̸", "nleqslant": "⩽̸", "nles": "⩽̸", "nless": "≮", "nLl": "⋘̸", "nlsim": "≴", "nlt": "≮", "nLt": "≪⃒", "nltri": "⋪", "nltrie": "⋬", "nLtv": "≪̸", "nmid": "∤", "NoBreak": "⁠", "NonBreakingSpace": " ", "nopf": "𝕟", "Nopf": "ℕ", "not": "¬", "Not": "⫬", "NotCongruent": "≢", "NotCupCap": "≭", "NotDoubleVerticalBar": "∦", "NotElement": "∉", "NotEqual": "≠", "NotEqualTilde": "≂̸", "NotExists": "∄", "NotGreater": "≯", "NotGreaterEqual": "≱", "NotGreaterFullEqual": "≧̸", "NotGreaterGreater": "≫̸", "NotGreaterLess": "≹", "NotGreaterSlantEqual": "⩾̸", "NotGreaterTilde": "≵", "NotHumpDownHump": "≎̸", "NotHumpEqual": "≏̸", "notin": "∉", "notindot": "⋵̸", "notinE": "⋹̸", "notinva": "∉", "notinvb": "⋷", "notinvc": "⋶", "NotLeftTriangle": "⋪", "NotLeftTriangleBar": "⧏̸", "NotLeftTriangleEqual": "⋬", "NotLess": "≮", "NotLessEqual": "≰", "NotLessGreater": "≸", "NotLessLess": "≪̸", "NotLessSlantEqual": "⩽̸", "NotLessTilde": "≴", "NotNestedGreaterGreater": "⪢̸", "NotNestedLessLess": "⪡̸", "notni": "∌", "notniva": "∌", "notnivb": "⋾", "notnivc": "⋽", "NotPrecedes": "⊀", "NotPrecedesEqual": "⪯̸", "NotPrecedesSlantEqual": "⋠", "NotReverseElement": "∌", "NotRightTriangle": "⋫", "NotRightTriangleBar": "⧐̸", "NotRightTriangleEqual": "⋭", "NotSquareSubset": "⊏̸", "NotSquareSubsetEqual": "⋢", "NotSquareSuperset": "⊐̸", "NotSquareSupersetEqual": "⋣", "NotSubset": "⊂⃒", "NotSubsetEqual": "⊈", "NotSucceeds": "⊁", "NotSucceedsEqual": "⪰̸", "NotSucceedsSlantEqual": "⋡", "NotSucceedsTilde": "≿̸", "NotSuperset": "⊃⃒", "NotSupersetEqual": "⊉", "NotTilde": "≁", "NotTildeEqual": "≄", "NotTildeFullEqual": "≇", "NotTildeTilde": "≉", "NotVerticalBar": "∤", "npar": "∦", "nparallel": "∦", "nparsl": "⫽⃥", "npart": "∂̸", "npolint": "⨔", "npr": "⊀", "nprcue": "⋠", "npre": "⪯̸", "nprec": "⊀", "npreceq": "⪯̸", "nrarr": "↛", "nrArr": "⇏", "nrarrc": "⤳̸", "nrarrw": "↝̸", "nrightarrow": "↛", "nRightarrow": "⇏", "nrtri": "⋫", "nrtrie": "⋭", "nsc": "⊁", "nsccue": "⋡", "nsce": "⪰̸", "nscr": "𝓃", "Nscr": "𝒩", "nshortmid": "∤", "nshortparallel": "∦", "nsim": "≁", "nsime": "≄", "nsimeq": "≄", "nsmid": "∤", "nspar": "∦", "nsqsube": "⋢", "nsqsupe": "⋣", "nsub": "⊄", "nsube": "⊈", "nsubE": "⫅̸", "nsubset": "⊂⃒", "nsubseteq": "⊈", "nsubseteqq": "⫅̸", "nsucc": "⊁", "nsucceq": "⪰̸", "nsup": "⊅", "nsupe": "⊉", "nsupE": "⫆̸", "nsupset": "⊃⃒", "nsupseteq": "⊉", "nsupseteqq": "⫆̸", "ntgl": "≹", "ntilde": "ñ", "Ntilde": "Ñ", "ntlg": "≸", "ntriangleleft": "⋪", "ntrianglelefteq": "⋬", "ntriangleright": "⋫", "ntrianglerighteq": "⋭", "nu": "ν", "Nu": "Ν", "num": "#", "numero": "№", "numsp": " ", "nvap": "≍⃒", "nvdash": "⊬", "nvDash": "⊭", "nVdash": "⊮", "nVDash": "⊯", "nvge": "≥⃒", "nvgt": ">⃒", "nvHarr": "⤄", "nvinfin": "⧞", "nvlArr": "⤂", "nvle": "≤⃒", "nvlt": "<⃒", "nvltrie": "⊴⃒", "nvrArr": "⤃", "nvrtrie": "⊵⃒", "nvsim": "∼⃒", "nwarhk": "⤣", "nwarr": "↖", "nwArr": "⇖", "nwarrow": "↖", "nwnear": "⤧", "oacute": "ó", "Oacute": "Ó", "oast": "⊛", "ocir": "⊚", "ocirc": "ô", "Ocirc": "Ô", "ocy": "о", "Ocy": "О", "odash": "⊝", "odblac": "ő", "Odblac": "Ő", "odiv": "⨸", "odot": "⊙", "odsold": "⦼", "oelig": "œ", "OElig": "Œ", "ofcir": "⦿", "ofr": "𝔬", "Ofr": "𝔒", "ogon": "˛", "ograve": "ò", "Ograve": "Ò", "ogt": "⧁", "ohbar": "⦵", "ohm": "Ω", "oint": "∮", "olarr": "↺", "olcir": "⦾", "olcross": "⦻", "oline": "‾", "olt": "⧀", "omacr": "ō", "Omacr": "Ō", "omega": "ω", "Omega": "Ω", "omicron": "ο", "Omicron": "Ο", "omid": "⦶", "ominus": "⊖", "oopf": "𝕠", "Oopf": "𝕆", "opar": "⦷", "OpenCurlyDoubleQuote": "“", "OpenCurlyQuote": "‘", "operp": "⦹", "oplus": "⊕", "or": "∨", "Or": "⩔", "orarr": "↻", "ord": "⩝", "order": "ℴ", "orderof": "ℴ", "ordf": "ª", "ordm": "º", "origof": "⊶", "oror": "⩖", "orslope": "⩗", "orv": "⩛", "oS": "Ⓢ", "oscr": "ℴ", "Oscr": "𝒪", "oslash": "ø", "Oslash": "Ø", "osol": "⊘", "otilde": "õ", "Otilde": "Õ", "otimes": "⊗", "Otimes": "⨷", "otimesas": "⨶", "ouml": "ö", "Ouml": "Ö", "ovbar": "⌽", "OverBar": "‾", "OverBrace": "⏞", "OverBracket": "⎴", "OverParenthesis": "⏜", "par": "∥", "para": "¶", "parallel": "∥", "parsim": "⫳", "parsl": "⫽", "part": "∂", "PartialD": "∂", "pcy": "п", "Pcy": "П", "percnt": "%", "period": ".", "permil": "‰", "perp": "⊥", "pertenk": "‱", "pfr": "𝔭", "Pfr": "𝔓", "phi": "φ", "Phi": "Φ", "phiv": "ϕ", "phmmat": "ℳ", "phone": "☎", "pi": "π", "Pi": "Π", "pitchfork": "⋔", "piv": "ϖ", "planck": "ℏ", "planckh": "ℎ", "plankv": "ℏ", "plus": "+", "plusacir": "⨣", "plusb": "⊞", "pluscir": "⨢", "plusdo": "∔", "plusdu": "⨥", "pluse": "⩲", "PlusMinus": "±", "plusmn": "±", "plussim": "⨦", "plustwo": "⨧", "pm": "±", "Poincareplane": "ℌ", "pointint": "⨕", "popf": "𝕡", "Popf": "ℙ", "pound": "£", "pr": "≺", "Pr": "⪻", "prap": "⪷", "prcue": "≼", "pre": "⪯", "prE": "⪳", "prec": "≺", "precapprox": "⪷", "preccurlyeq": "≼", "Precedes": "≺", "PrecedesEqual": "⪯", "PrecedesSlantEqual": "≼", "PrecedesTilde": "≾", "preceq": "⪯", "precnapprox": "⪹", "precneqq": "⪵", "precnsim": "⋨", "precsim": "≾", "prime": "′", "Prime": "″", "primes": "ℙ", "prnap": "⪹", "prnE": "⪵", "prnsim": "⋨", "prod": "∏", "Product": "∏", "profalar": "⌮", "profline": "⌒", "profsurf": "⌓", "prop": "∝", "Proportion": "∷", "Proportional": "∝", "propto": "∝", "prsim": "≾", "prurel": "⊰", "pscr": "𝓅", "Pscr": "𝒫", "psi": "ψ", "Psi": "Ψ", "puncsp": " ", "qfr": "𝔮", "Qfr": "𝔔", "qint": "⨌", "qopf": "𝕢", "Qopf": "ℚ", "qprime": "⁗", "qscr": "𝓆", "Qscr": "𝒬", "quaternions": "ℍ", "quatint": "⨖", "quest": "?", "questeq": "≟", "quot": '"', "QUOT": '"', "rAarr": "⇛", "race": "∽̱", "racute": "ŕ", "Racute": "Ŕ", "radic": "√", "raemptyv": "⦳", "rang": "⟩", "Rang": "⟫", "rangd": "⦒", "range": "⦥", "rangle": "⟩", "raquo": "»", "rarr": "→", "rArr": "⇒", "Rarr": "↠", "rarrap": "⥵", "rarrb": "⇥", "rarrbfs": "⤠", "rarrc": "⤳", "rarrfs": "⤞", "rarrhk": "↪", "rarrlp": "↬", "rarrpl": "⥅", "rarrsim": "⥴", "rarrtl": "↣", "Rarrtl": "⤖", "rarrw": "↝", "ratail": "⤚", "rAtail": "⤜", "ratio": "∶", "rationals": "ℚ", "rbarr": "⤍", "rBarr": "⤏", "RBarr": "⤐", "rbbrk": "❳", "rbrace": "}", "rbrack": "]", "rbrke": "⦌", "rbrksld": "⦎", "rbrkslu": "⦐", "rcaron": "ř", "Rcaron": "Ř", "rcedil": "ŗ", "Rcedil": "Ŗ", "rceil": "⌉", "rcub": "}", "rcy": "р", "Rcy": "Р", "rdca": "⤷", "rdldhar": "⥩", "rdquo": "”", "rdquor": "”", "rdsh": "↳", "Re": "ℜ", "real": "ℜ", "realine": "ℛ", "realpart": "ℜ", "reals": "ℝ", "rect": "▭", "reg": "®", "REG": "®", "ReverseElement": "∋", "ReverseEquilibrium": "⇋", "ReverseUpEquilibrium": "⥯", "rfisht": "⥽", "rfloor": "⌋", "rfr": "𝔯", "Rfr": "ℜ", "rHar": "⥤", "rhard": "⇁", "rharu": "⇀", "rharul": "⥬", "rho": "ρ", "Rho": "Ρ", "rhov": "ϱ", "RightAngleBracket": "⟩", "rightarrow": "→", "Rightarrow": "⇒", "RightArrow": "→", "RightArrowBar": "⇥", "RightArrowLeftArrow": "⇄", "rightarrowtail": "↣", "RightCeiling": "⌉", "RightDoubleBracket": "⟧", "RightDownTeeVector": "⥝", "RightDownVector": "⇂", "RightDownVectorBar": "⥕", "RightFloor": "⌋", "rightharpoondown": "⇁", "rightharpoonup": "⇀", "rightleftarrows": "⇄", "rightleftharpoons": "⇌", "rightrightarrows": "⇉", "rightsquigarrow": "↝", "RightTee": "⊢", "RightTeeArrow": "↦", "RightTeeVector": "⥛", "rightthreetimes": "⋌", "RightTriangle": "⊳", "RightTriangleBar": "⧐", "RightTriangleEqual": "⊵", "RightUpDownVector": "⥏", "RightUpTeeVector": "⥜", "RightUpVector": "↾", "RightUpVectorBar": "⥔", "RightVector": "⇀", "RightVectorBar": "⥓", "ring": "˚", "risingdotseq": "≓", "rlarr": "⇄", "rlhar": "⇌", "rlm": "‏", "rmoust": "⎱", "rmoustache": "⎱", "rnmid": "⫮", "roang": "⟭", "roarr": "⇾", "robrk": "⟧", "ropar": "⦆", "ropf": "𝕣", "Ropf": "ℝ", "roplus": "⨮", "rotimes": "⨵", "RoundImplies": "⥰", "rpar": ")", "rpargt": "⦔", "rppolint": "⨒", "rrarr": "⇉", "Rrightarrow": "⇛", "rsaquo": "›", "rscr": "𝓇", "Rscr": "ℛ", "rsh": "↱", "Rsh": "↱", "rsqb": "]", "rsquo": "’", "rsquor": "’", "rthree": "⋌", "rtimes": "⋊", "rtri": "▹", "rtrie": "⊵", "rtrif": "▸", "rtriltri": "⧎", "RuleDelayed": "⧴", "ruluhar": "⥨", "rx": "℞", "sacute": "ś", "Sacute": "Ś", "sbquo": "‚", "sc": "≻", "Sc": "⪼", "scap": "⪸", "scaron": "š", "Scaron": "Š", "sccue": "≽", "sce": "⪰", "scE": "⪴", "scedil": "ş", "Scedil": "Ş", "scirc": "ŝ", "Scirc": "Ŝ", "scnap": "⪺", "scnE": "⪶", "scnsim": "⋩", "scpolint": "⨓", "scsim": "≿", "scy": "с", "Scy": "С", "sdot": "⋅", "sdotb": "⊡", "sdote": "⩦", "searhk": "⤥", "searr": "↘", "seArr": "⇘", "searrow": "↘", "sect": "§", "semi": ";", "seswar": "⤩", "setminus": "∖", "setmn": "∖", "sext": "✶", "sfr": "𝔰", "Sfr": "𝔖", "sfrown": "⌢", "sharp": "♯", "shchcy": "щ", "SHCHcy": "Щ", "shcy": "ш", "SHcy": "Ш", "ShortDownArrow": "↓", "ShortLeftArrow": "←", "shortmid": "∣", "shortparallel": "∥", "ShortRightArrow": "→", "ShortUpArrow": "↑", "shy": "­", "sigma": "σ", "Sigma": "Σ", "sigmaf": "ς", "sigmav": "ς", "sim": "∼", "simdot": "⩪", "sime": "≃", "simeq": "≃", "simg": "⪞", "simgE": "⪠", "siml": "⪝", "simlE": "⪟", "simne": "≆", "simplus": "⨤", "simrarr": "⥲", "slarr": "←", "SmallCircle": "∘", "smallsetminus": "∖", "smashp": "⨳", "smeparsl": "⧤", "smid": "∣", "smile": "⌣", "smt": "⪪", "smte": "⪬", "smtes": "⪬︀", "softcy": "ь", "SOFTcy": "Ь", "sol": "/", "solb": "⧄", "solbar": "⌿", "sopf": "𝕤", "Sopf": "𝕊", "spades": "♠", "spadesuit": "♠", "spar": "∥", "sqcap": "⊓", "sqcaps": "⊓︀", "sqcup": "⊔", "sqcups": "⊔︀", "Sqrt": "√", "sqsub": "⊏", "sqsube": "⊑", "sqsubset": "⊏", "sqsubseteq": "⊑", "sqsup": "⊐", "sqsupe": "⊒", "sqsupset": "⊐", "sqsupseteq": "⊒", "squ": "□", "square": "□", "Square": "□", "SquareIntersection": "⊓", "SquareSubset": "⊏", "SquareSubsetEqual": "⊑", "SquareSuperset": "⊐", "SquareSupersetEqual": "⊒", "SquareUnion": "⊔", "squarf": "▪", "squf": "▪", "srarr": "→", "sscr": "𝓈", "Sscr": "𝒮", "ssetmn": "∖", "ssmile": "⌣", "sstarf": "⋆", "star": "☆", "Star": "⋆", "starf": "★", "straightepsilon": "ϵ", "straightphi": "ϕ", "strns": "¯", "sub": "⊂", "Sub": "⋐", "subdot": "⪽", "sube": "⊆", "subE": "⫅", "subedot": "⫃", "submult": "⫁", "subne": "⊊", "subnE": "⫋", "subplus": "⪿", "subrarr": "⥹", "subset": "⊂", "Subset": "⋐", "subseteq": "⊆", "subseteqq": "⫅", "SubsetEqual": "⊆", "subsetneq": "⊊", "subsetneqq": "⫋", "subsim": "⫇", "subsub": "⫕", "subsup": "⫓", "succ": "≻", "succapprox": "⪸", "succcurlyeq": "≽", "Succeeds": "≻", "SucceedsEqual": "⪰", "SucceedsSlantEqual": "≽", "SucceedsTilde": "≿", "succeq": "⪰", "succnapprox": "⪺", "succneqq": "⪶", "succnsim": "⋩", "succsim": "≿", "SuchThat": "∋", "sum": "∑", "Sum": "∑", "sung": "♪", "sup": "⊃", "Sup": "⋑", "sup1": "¹", "sup2": "²", "sup3": "³", "supdot": "⪾", "supdsub": "⫘", "supe": "⊇", "supE": "⫆", "supedot": "⫄", "Superset": "⊃", "SupersetEqual": "⊇", "suphsol": "⟉", "suphsub": "⫗", "suplarr": "⥻", "supmult": "⫂", "supne": "⊋", "supnE": "⫌", "supplus": "⫀", "supset": "⊃", "Supset": "⋑", "supseteq": "⊇", "supseteqq": "⫆", "supsetneq": "⊋", "supsetneqq": "⫌", "supsim": "⫈", "supsub": "⫔", "supsup": "⫖", "swarhk": "⤦", "swarr": "↙", "swArr": "⇙", "swarrow": "↙", "swnwar": "⤪", "szlig": "ß", "Tab": "	", "target": "⌖", "tau": "τ", "Tau": "Τ", "tbrk": "⎴", "tcaron": "ť", "Tcaron": "Ť", "tcedil": "ţ", "Tcedil": "Ţ", "tcy": "т", "Tcy": "Т", "tdot": "⃛", "telrec": "⌕", "tfr": "𝔱", "Tfr": "𝔗", "there4": "∴", "therefore": "∴", "Therefore": "∴", "theta": "θ", "Theta": "Θ", "thetasym": "ϑ", "thetav": "ϑ", "thickapprox": "≈", "thicksim": "∼", "ThickSpace": "  ", "thinsp": " ", "ThinSpace": " ", "thkap": "≈", "thksim": "∼", "thorn": "þ", "THORN": "Þ", "tilde": "˜", "Tilde": "∼", "TildeEqual": "≃", "TildeFullEqual": "≅", "TildeTilde": "≈", "times": "×", "timesb": "⊠", "timesbar": "⨱", "timesd": "⨰", "tint": "∭", "toea": "⤨", "top": "⊤", "topbot": "⌶", "topcir": "⫱", "topf": "𝕥", "Topf": "𝕋", "topfork": "⫚", "tosa": "⤩", "tprime": "‴", "trade": "™", "TRADE": "™", "triangle": "▵", "triangledown": "▿", "triangleleft": "◃", "trianglelefteq": "⊴", "triangleq": "≜", "triangleright": "▹", "trianglerighteq": "⊵", "tridot": "◬", "trie": "≜", "triminus": "⨺", "TripleDot": "⃛", "triplus": "⨹", "trisb": "⧍", "tritime": "⨻", "trpezium": "⏢", "tscr": "𝓉", "Tscr": "𝒯", "tscy": "ц", "TScy": "Ц", "tshcy": "ћ", "TSHcy": "Ћ", "tstrok": "ŧ", "Tstrok": "Ŧ", "twixt": "≬", "twoheadleftarrow": "↞", "twoheadrightarrow": "↠", "uacute": "ú", "Uacute": "Ú", "uarr": "↑", "uArr": "⇑", "Uarr": "↟", "Uarrocir": "⥉", "ubrcy": "ў", "Ubrcy": "Ў", "ubreve": "ŭ", "Ubreve": "Ŭ", "ucirc": "û", "Ucirc": "Û", "ucy": "у", "Ucy": "У", "udarr": "⇅", "udblac": "ű", "Udblac": "Ű", "udhar": "⥮", "ufisht": "⥾", "ufr": "𝔲", "Ufr": "𝔘", "ugrave": "ù", "Ugrave": "Ù", "uHar": "⥣", "uharl": "↿", "uharr": "↾", "uhblk": "▀", "ulcorn": "⌜", "ulcorner": "⌜", "ulcrop": "⌏", "ultri": "◸", "umacr": "ū", "Umacr": "Ū", "uml": "¨", "UnderBar": "_", "UnderBrace": "⏟", "UnderBracket": "⎵", "UnderParenthesis": "⏝", "Union": "⋃", "UnionPlus": "⊎", "uogon": "ų", "Uogon": "Ų", "uopf": "𝕦", "Uopf": "𝕌", "uparrow": "↑", "Uparrow": "⇑", "UpArrow": "↑", "UpArrowBar": "⤒", "UpArrowDownArrow": "⇅", "updownarrow": "↕", "Updownarrow": "⇕", "UpDownArrow": "↕", "UpEquilibrium": "⥮", "upharpoonleft": "↿", "upharpoonright": "↾", "uplus": "⊎", "UpperLeftArrow": "↖", "UpperRightArrow": "↗", "upsi": "υ", "Upsi": "ϒ", "upsih": "ϒ", "upsilon": "υ", "Upsilon": "Υ", "UpTee": "⊥", "UpTeeArrow": "↥", "upuparrows": "⇈", "urcorn": "⌝", "urcorner": "⌝", "urcrop": "⌎", "uring": "ů", "Uring": "Ů", "urtri": "◹", "uscr": "𝓊", "Uscr": "𝒰", "utdot": "⋰", "utilde": "ũ", "Utilde": "Ũ", "utri": "▵", "utrif": "▴", "uuarr": "⇈", "uuml": "ü", "Uuml": "Ü", "uwangle": "⦧", "vangrt": "⦜", "varepsilon": "ϵ", "varkappa": "ϰ", "varnothing": "∅", "varphi": "ϕ", "varpi": "ϖ", "varpropto": "∝", "varr": "↕", "vArr": "⇕", "varrho": "ϱ", "varsigma": "ς", "varsubsetneq": "⊊︀", "varsubsetneqq": "⫋︀", "varsupsetneq": "⊋︀", "varsupsetneqq": "⫌︀", "vartheta": "ϑ", "vartriangleleft": "⊲", "vartriangleright": "⊳", "vBar": "⫨", "Vbar": "⫫", "vBarv": "⫩", "vcy": "в", "Vcy": "В", "vdash": "⊢", "vDash": "⊨", "Vdash": "⊩", "VDash": "⊫", "Vdashl": "⫦", "vee": "∨", "Vee": "⋁", "veebar": "⊻", "veeeq": "≚", "vellip": "⋮", "verbar": "|", "Verbar": "‖", "vert": "|", "Vert": "‖", "VerticalBar": "∣", "VerticalLine": "|", "VerticalSeparator": "❘", "VerticalTilde": "≀", "VeryThinSpace": " ", "vfr": "𝔳", "Vfr": "𝔙", "vltri": "⊲", "vnsub": "⊂⃒", "vnsup": "⊃⃒", "vopf": "𝕧", "Vopf": "𝕍", "vprop": "∝", "vrtri": "⊳", "vscr": "𝓋", "Vscr": "𝒱", "vsubne": "⊊︀", "vsubnE": "⫋︀", "vsupne": "⊋︀", "vsupnE": "⫌︀", "Vvdash": "⊪", "vzigzag": "⦚", "wcirc": "ŵ", "Wcirc": "Ŵ", "wedbar": "⩟", "wedge": "∧", "Wedge": "⋀", "wedgeq": "≙", "weierp": "℘", "wfr": "𝔴", "Wfr": "𝔚", "wopf": "𝕨", "Wopf": "𝕎", "wp": "℘", "wr": "≀", "wreath": "≀", "wscr": "𝓌", "Wscr": "𝒲", "xcap": "⋂", "xcirc": "◯", "xcup": "⋃", "xdtri": "▽", "xfr": "𝔵", "Xfr": "𝔛", "xharr": "⟷", "xhArr": "⟺", "xi": "ξ", "Xi": "Ξ", "xlarr": "⟵", "xlArr": "⟸", "xmap": "⟼", "xnis": "⋻", "xodot": "⨀", "xopf": "𝕩", "Xopf": "𝕏", "xoplus": "⨁", "xotime": "⨂", "xrarr": "⟶", "xrArr": "⟹", "xscr": "𝓍", "Xscr": "𝒳", "xsqcup": "⨆", "xuplus": "⨄", "xutri": "△", "xvee": "⋁", "xwedge": "⋀", "yacute": "ý", "Yacute": "Ý", "yacy": "я", "YAcy": "Я", "ycirc": "ŷ", "Ycirc": "Ŷ", "ycy": "ы", "Ycy": "Ы", "yen": "¥", "yfr": "𝔶", "Yfr": "𝔜", "yicy": "ї", "YIcy": "Ї", "yopf": "𝕪", "Yopf": "𝕐", "yscr": "𝓎", "Yscr": "𝒴", "yucy": "ю", "YUcy": "Ю", "yuml": "ÿ", "Yuml": "Ÿ", "zacute": "ź", "Zacute": "Ź", "zcaron": "ž", "Zcaron": "Ž", "zcy": "з", "Zcy": "З", "zdot": "ż", "Zdot": "Ż", "zeetrf": "ℨ", "ZeroWidthSpace": "​", "zeta": "ζ", "Zeta": "Ζ", "zfr": "𝔷", "Zfr": "ℨ", "zhcy": "ж", "ZHcy": "Ж", "zigrarr": "⇝", "zopf": "𝕫", "Zopf": "ℤ", "zscr": "𝓏", "Zscr": "𝒵", "zwj": "‍", "zwnj": "‌" };
        var decodeMapLegacy = { "aacute": "á", "Aacute": "Á", "acirc": "â", "Acirc": "Â", "acute": "´", "aelig": "æ", "AElig": "Æ", "agrave": "à", "Agrave": "À", "amp": "&", "AMP": "&", "aring": "å", "Aring": "Å", "atilde": "ã", "Atilde": "Ã", "auml": "ä", "Auml": "Ä", "brvbar": "¦", "ccedil": "ç", "Ccedil": "Ç", "cedil": "¸", "cent": "¢", "copy": "©", "COPY": "©", "curren": "¤", "deg": "°", "divide": "÷", "eacute": "é", "Eacute": "É", "ecirc": "ê", "Ecirc": "Ê", "egrave": "è", "Egrave": "È", "eth": "ð", "ETH": "Ð", "euml": "ë", "Euml": "Ë", "frac12": "½", "frac14": "¼", "frac34": "¾", "gt": ">", "GT": ">", "iacute": "í", "Iacute": "Í", "icirc": "î", "Icirc": "Î", "iexcl": "¡", "igrave": "ì", "Igrave": "Ì", "iquest": "¿", "iuml": "ï", "Iuml": "Ï", "laquo": "«", "lt": "<", "LT": "<", "macr": "¯", "micro": "µ", "middot": "·", "nbsp": " ", "not": "¬", "ntilde": "ñ", "Ntilde": "Ñ", "oacute": "ó", "Oacute": "Ó", "ocirc": "ô", "Ocirc": "Ô", "ograve": "ò", "Ograve": "Ò", "ordf": "ª", "ordm": "º", "oslash": "ø", "Oslash": "Ø", "otilde": "õ", "Otilde": "Õ", "ouml": "ö", "Ouml": "Ö", "para": "¶", "plusmn": "±", "pound": "£", "quot": '"', "QUOT": '"', "raquo": "»", "reg": "®", "REG": "®", "sect": "§", "shy": "­", "sup1": "¹", "sup2": "²", "sup3": "³", "szlig": "ß", "thorn": "þ", "THORN": "Þ", "times": "×", "uacute": "ú", "Uacute": "Ú", "ucirc": "û", "Ucirc": "Û", "ugrave": "ù", "Ugrave": "Ù", "uml": "¨", "uuml": "ü", "Uuml": "Ü", "yacute": "ý", "Yacute": "Ý", "yen": "¥", "yuml": "ÿ" };
        var decodeMapNumeric = { "0": "�", "128": "€", "130": "‚", "131": "ƒ", "132": "„", "133": "…", "134": "†", "135": "‡", "136": "ˆ", "137": "‰", "138": "Š", "139": "‹", "140": "Œ", "142": "Ž", "145": "‘", "146": "’", "147": "“", "148": "”", "149": "•", "150": "–", "151": "—", "152": "˜", "153": "™", "154": "š", "155": "›", "156": "œ", "158": "ž", "159": "Ÿ" };
        var invalidReferenceCodePoints = [1, 2, 3, 4, 5, 6, 7, 8, 11, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31, 127, 128, 129, 130, 131, 132, 133, 134, 135, 136, 137, 138, 139, 140, 141, 142, 143, 144, 145, 146, 147, 148, 149, 150, 151, 152, 153, 154, 155, 156, 157, 158, 159, 64976, 64977, 64978, 64979, 64980, 64981, 64982, 64983, 64984, 64985, 64986, 64987, 64988, 64989, 64990, 64991, 64992, 64993, 64994, 64995, 64996, 64997, 64998, 64999, 65e3, 65001, 65002, 65003, 65004, 65005, 65006, 65007, 65534, 65535, 131070, 131071, 196606, 196607, 262142, 262143, 327678, 327679, 393214, 393215, 458750, 458751, 524286, 524287, 589822, 589823, 655358, 655359, 720894, 720895, 786430, 786431, 851966, 851967, 917502, 917503, 983038, 983039, 1048574, 1048575, 1114110, 1114111];
        var stringFromCharCode = String.fromCharCode;
        var object = {};
        var hasOwnProperty = object.hasOwnProperty;
        var has = function(object2, propertyName) {
          return hasOwnProperty.call(object2, propertyName);
        };
        var contains = function(array, value) {
          var index = -1;
          var length = array.length;
          while (++index < length) {
            if (array[index] == value) {
              return true;
            }
          }
          return false;
        };
        var merge = function(options, defaults) {
          if (!options) {
            return defaults;
          }
          var result = {};
          var key2;
          for (key2 in defaults) {
            result[key2] = has(options, key2) ? options[key2] : defaults[key2];
          }
          return result;
        };
        var codePointToSymbol = function(codePoint, strict) {
          var output = "";
          if (codePoint >= 55296 && codePoint <= 57343 || codePoint > 1114111) {
            if (strict) {
              parseError("character reference outside the permissible Unicode range");
            }
            return "�";
          }
          if (has(decodeMapNumeric, codePoint)) {
            if (strict) {
              parseError("disallowed character reference");
            }
            return decodeMapNumeric[codePoint];
          }
          if (strict && contains(invalidReferenceCodePoints, codePoint)) {
            parseError("disallowed character reference");
          }
          if (codePoint > 65535) {
            codePoint -= 65536;
            output += stringFromCharCode(codePoint >>> 10 & 1023 | 55296);
            codePoint = 56320 | codePoint & 1023;
          }
          output += stringFromCharCode(codePoint);
          return output;
        };
        var hexEscape = function(codePoint) {
          return "&#x" + codePoint.toString(16).toUpperCase() + ";";
        };
        var decEscape = function(codePoint) {
          return "&#" + codePoint + ";";
        };
        var parseError = function(message) {
          throw Error("Parse error: " + message);
        };
        var encode = function(string, options) {
          options = merge(options, encode.options);
          var strict = options.strict;
          if (strict && regexInvalidRawCodePoint.test(string)) {
            parseError("forbidden code point");
          }
          var encodeEverything = options.encodeEverything;
          var useNamedReferences = options.useNamedReferences;
          var allowUnsafeSymbols = options.allowUnsafeSymbols;
          var escapeCodePoint = options.decimal ? decEscape : hexEscape;
          var escapeBmpSymbol = function(symbol) {
            return escapeCodePoint(symbol.charCodeAt(0));
          };
          if (encodeEverything) {
            string = string.replace(regexAsciiWhitelist, function(symbol) {
              if (useNamedReferences && has(encodeMap, symbol)) {
                return "&" + encodeMap[symbol] + ";";
              }
              return escapeBmpSymbol(symbol);
            });
            if (useNamedReferences) {
              string = string.replace(/&gt;\u20D2/g, "&nvgt;").replace(/&lt;\u20D2/g, "&nvlt;").replace(/&#x66;&#x6A;/g, "&fjlig;");
            }
            if (useNamedReferences) {
              string = string.replace(regexEncodeNonAscii, function(string2) {
                return "&" + encodeMap[string2] + ";";
              });
            }
          } else if (useNamedReferences) {
            if (!allowUnsafeSymbols) {
              string = string.replace(regexEscape, function(string2) {
                return "&" + encodeMap[string2] + ";";
              });
            }
            string = string.replace(/&gt;\u20D2/g, "&nvgt;").replace(/&lt;\u20D2/g, "&nvlt;");
            string = string.replace(regexEncodeNonAscii, function(string2) {
              return "&" + encodeMap[string2] + ";";
            });
          } else if (!allowUnsafeSymbols) {
            string = string.replace(regexEscape, escapeBmpSymbol);
          }
          return string.replace(regexAstralSymbols, function($0) {
            var high = $0.charCodeAt(0);
            var low = $0.charCodeAt(1);
            var codePoint = (high - 55296) * 1024 + low - 56320 + 65536;
            return escapeCodePoint(codePoint);
          }).replace(regexBmpWhitelist, escapeBmpSymbol);
        };
        encode.options = {
          "allowUnsafeSymbols": false,
          "encodeEverything": false,
          "strict": false,
          "useNamedReferences": false,
          "decimal": false
        };
        var decode = function(html, options) {
          options = merge(options, decode.options);
          var strict = options.strict;
          if (strict && regexInvalidEntity.test(html)) {
            parseError("malformed character reference");
          }
          return html.replace(regexDecode, function($0, $1, $2, $3, $4, $5, $6, $7, $8) {
            var codePoint;
            var semicolon;
            var decDigits;
            var hexDigits;
            var reference;
            var next;
            if ($1) {
              reference = $1;
              return decodeMap[reference];
            }
            if ($2) {
              reference = $2;
              next = $3;
              if (next && options.isAttributeValue) {
                if (strict && next == "=") {
                  parseError("`&` did not start a character reference");
                }
                return $0;
              } else {
                if (strict) {
                  parseError(
                    "named character reference was not terminated by a semicolon"
                  );
                }
                return decodeMapLegacy[reference] + (next || "");
              }
            }
            if ($4) {
              decDigits = $4;
              semicolon = $5;
              if (strict && !semicolon) {
                parseError("character reference was not terminated by a semicolon");
              }
              codePoint = parseInt(decDigits, 10);
              return codePointToSymbol(codePoint, strict);
            }
            if ($6) {
              hexDigits = $6;
              semicolon = $7;
              if (strict && !semicolon) {
                parseError("character reference was not terminated by a semicolon");
              }
              codePoint = parseInt(hexDigits, 16);
              return codePointToSymbol(codePoint, strict);
            }
            if (strict) {
              parseError(
                "named character reference was not terminated by a semicolon"
              );
            }
            return $0;
          });
        };
        decode.options = {
          "isAttributeValue": false,
          "strict": false
        };
        var escape = function(string) {
          return string.replace(regexEscape, function($0) {
            return escapeMap[$0];
          });
        };
        var he = {
          "version": "1.2.0",
          "encode": encode,
          "decode": decode,
          "escape": escape,
          "unescape": decode
        };
        if (typeof define == "function" && typeof define.amd == "object" && define.amd) {
          define(function() {
            return he;
          });
        } else if (freeExports && !freeExports.nodeType) {
          if (freeModule) {
            freeModule.exports = he;
          } else {
            for (var key in he) {
              has(he, key) && (freeExports[key] = he[key]);
            }
          }
        } else {
          root.he = he;
        }
      })(exports);
    }
  });

  // node_modules/.pnpm/node-html-parser@6.1.13/node_modules/node-html-parser/dist/nodes/node.js
  var require_node = __commonJS({
    "node_modules/.pnpm/node-html-parser@6.1.13/node_modules/node-html-parser/dist/nodes/node.js"(exports) {
      "use strict";
      Object.defineProperty(exports, "__esModule", { value: true });
      var he_1 = require_he();
      var Node = (
        /** @class */
        (function() {
          function Node2(parentNode, range) {
            if (parentNode === void 0) {
              parentNode = null;
            }
            this.parentNode = parentNode;
            this.childNodes = [];
            Object.defineProperty(this, "range", {
              enumerable: false,
              writable: true,
              configurable: true,
              value: range !== null && range !== void 0 ? range : [-1, -1]
            });
          }
          Node2.prototype.remove = function() {
            var _this = this;
            if (this.parentNode) {
              var children2 = this.parentNode.childNodes;
              this.parentNode.childNodes = children2.filter(function(child) {
                return _this !== child;
              });
              this.parentNode = null;
            }
            return this;
          };
          Object.defineProperty(Node2.prototype, "innerText", {
            get: function() {
              return this.rawText;
            },
            enumerable: false,
            configurable: true
          });
          Object.defineProperty(Node2.prototype, "textContent", {
            get: function() {
              return (0, he_1.decode)(this.rawText);
            },
            set: function(val) {
              this.rawText = (0, he_1.encode)(val);
            },
            enumerable: false,
            configurable: true
          });
          return Node2;
        })()
      );
      exports.default = Node;
    }
  });

  // node_modules/.pnpm/node-html-parser@6.1.13/node_modules/node-html-parser/dist/nodes/type.js
  var require_type = __commonJS({
    "node_modules/.pnpm/node-html-parser@6.1.13/node_modules/node-html-parser/dist/nodes/type.js"(exports) {
      "use strict";
      Object.defineProperty(exports, "__esModule", { value: true });
      var NodeType;
      (function(NodeType2) {
        NodeType2[NodeType2["ELEMENT_NODE"] = 1] = "ELEMENT_NODE";
        NodeType2[NodeType2["TEXT_NODE"] = 3] = "TEXT_NODE";
        NodeType2[NodeType2["COMMENT_NODE"] = 8] = "COMMENT_NODE";
      })(NodeType || (NodeType = {}));
      exports.default = NodeType;
    }
  });

  // node_modules/.pnpm/node-html-parser@6.1.13/node_modules/node-html-parser/dist/nodes/comment.js
  var require_comment = __commonJS({
    "node_modules/.pnpm/node-html-parser@6.1.13/node_modules/node-html-parser/dist/nodes/comment.js"(exports) {
      "use strict";
      var __extends = exports && exports.__extends || /* @__PURE__ */ (function() {
        var extendStatics = function(d, b) {
          extendStatics = Object.setPrototypeOf || { __proto__: [] } instanceof Array && function(d2, b2) {
            d2.__proto__ = b2;
          } || function(d2, b2) {
            for (var p in b2) if (Object.prototype.hasOwnProperty.call(b2, p)) d2[p] = b2[p];
          };
          return extendStatics(d, b);
        };
        return function(d, b) {
          if (typeof b !== "function" && b !== null)
            throw new TypeError("Class extends value " + String(b) + " is not a constructor or null");
          extendStatics(d, b);
          function __() {
            this.constructor = d;
          }
          d.prototype = b === null ? Object.create(b) : (__.prototype = b.prototype, new __());
        };
      })();
      var __importDefault = exports && exports.__importDefault || function(mod) {
        return mod && mod.__esModule ? mod : { "default": mod };
      };
      Object.defineProperty(exports, "__esModule", { value: true });
      var node_1 = __importDefault(require_node());
      var type_1 = __importDefault(require_type());
      var CommentNode = (
        /** @class */
        (function(_super) {
          __extends(CommentNode2, _super);
          function CommentNode2(rawText, parentNode, range, rawTagName) {
            if (parentNode === void 0) {
              parentNode = null;
            }
            if (rawTagName === void 0) {
              rawTagName = "!--";
            }
            var _this = _super.call(this, parentNode, range) || this;
            _this.rawText = rawText;
            _this.rawTagName = rawTagName;
            _this.nodeType = type_1.default.COMMENT_NODE;
            return _this;
          }
          CommentNode2.prototype.clone = function() {
            return new CommentNode2(this.rawText, null, void 0, this.rawTagName);
          };
          Object.defineProperty(CommentNode2.prototype, "text", {
            /**
             * Get unescaped text value of current node and its children.
             * @return {string} text content
             */
            get: function() {
              return this.rawText;
            },
            enumerable: false,
            configurable: true
          });
          CommentNode2.prototype.toString = function() {
            return "<!--".concat(this.rawText, "-->");
          };
          return CommentNode2;
        })(node_1.default)
      );
      exports.default = CommentNode;
    }
  });

  // node_modules/.pnpm/domelementtype@2.3.0/node_modules/domelementtype/lib/index.js
  var require_lib = __commonJS({
    "node_modules/.pnpm/domelementtype@2.3.0/node_modules/domelementtype/lib/index.js"(exports) {
      "use strict";
      Object.defineProperty(exports, "__esModule", { value: true });
      exports.Doctype = exports.CDATA = exports.Tag = exports.Style = exports.Script = exports.Comment = exports.Directive = exports.Text = exports.Root = exports.isTag = exports.ElementType = void 0;
      var ElementType;
      (function(ElementType2) {
        ElementType2["Root"] = "root";
        ElementType2["Text"] = "text";
        ElementType2["Directive"] = "directive";
        ElementType2["Comment"] = "comment";
        ElementType2["Script"] = "script";
        ElementType2["Style"] = "style";
        ElementType2["Tag"] = "tag";
        ElementType2["CDATA"] = "cdata";
        ElementType2["Doctype"] = "doctype";
      })(ElementType = exports.ElementType || (exports.ElementType = {}));
      function isTag(elem) {
        return elem.type === ElementType.Tag || elem.type === ElementType.Script || elem.type === ElementType.Style;
      }
      exports.isTag = isTag;
      exports.Root = ElementType.Root;
      exports.Text = ElementType.Text;
      exports.Directive = ElementType.Directive;
      exports.Comment = ElementType.Comment;
      exports.Script = ElementType.Script;
      exports.Style = ElementType.Style;
      exports.Tag = ElementType.Tag;
      exports.CDATA = ElementType.CDATA;
      exports.Doctype = ElementType.Doctype;
    }
  });

  // node_modules/.pnpm/domhandler@5.0.3/node_modules/domhandler/lib/node.js
  var require_node2 = __commonJS({
    "node_modules/.pnpm/domhandler@5.0.3/node_modules/domhandler/lib/node.js"(exports) {
      "use strict";
      var __extends = exports && exports.__extends || /* @__PURE__ */ (function() {
        var extendStatics = function(d, b) {
          extendStatics = Object.setPrototypeOf || { __proto__: [] } instanceof Array && function(d2, b2) {
            d2.__proto__ = b2;
          } || function(d2, b2) {
            for (var p in b2) if (Object.prototype.hasOwnProperty.call(b2, p)) d2[p] = b2[p];
          };
          return extendStatics(d, b);
        };
        return function(d, b) {
          if (typeof b !== "function" && b !== null)
            throw new TypeError("Class extends value " + String(b) + " is not a constructor or null");
          extendStatics(d, b);
          function __() {
            this.constructor = d;
          }
          d.prototype = b === null ? Object.create(b) : (__.prototype = b.prototype, new __());
        };
      })();
      var __assign = exports && exports.__assign || function() {
        __assign = Object.assign || function(t) {
          for (var s, i = 1, n = arguments.length; i < n; i++) {
            s = arguments[i];
            for (var p in s) if (Object.prototype.hasOwnProperty.call(s, p))
              t[p] = s[p];
          }
          return t;
        };
        return __assign.apply(this, arguments);
      };
      Object.defineProperty(exports, "__esModule", { value: true });
      exports.cloneNode = exports.hasChildren = exports.isDocument = exports.isDirective = exports.isComment = exports.isText = exports.isCDATA = exports.isTag = exports.Element = exports.Document = exports.CDATA = exports.NodeWithChildren = exports.ProcessingInstruction = exports.Comment = exports.Text = exports.DataNode = exports.Node = void 0;
      var domelementtype_1 = require_lib();
      var Node = (
        /** @class */
        (function() {
          function Node2() {
            this.parent = null;
            this.prev = null;
            this.next = null;
            this.startIndex = null;
            this.endIndex = null;
          }
          Object.defineProperty(Node2.prototype, "parentNode", {
            // Read-write aliases for properties
            /**
             * Same as {@link parent}.
             * [DOM spec](https://dom.spec.whatwg.org)-compatible alias.
             */
            get: function() {
              return this.parent;
            },
            set: function(parent) {
              this.parent = parent;
            },
            enumerable: false,
            configurable: true
          });
          Object.defineProperty(Node2.prototype, "previousSibling", {
            /**
             * Same as {@link prev}.
             * [DOM spec](https://dom.spec.whatwg.org)-compatible alias.
             */
            get: function() {
              return this.prev;
            },
            set: function(prev) {
              this.prev = prev;
            },
            enumerable: false,
            configurable: true
          });
          Object.defineProperty(Node2.prototype, "nextSibling", {
            /**
             * Same as {@link next}.
             * [DOM spec](https://dom.spec.whatwg.org)-compatible alias.
             */
            get: function() {
              return this.next;
            },
            set: function(next) {
              this.next = next;
            },
            enumerable: false,
            configurable: true
          });
          Node2.prototype.cloneNode = function(recursive) {
            if (recursive === void 0) {
              recursive = false;
            }
            return cloneNode(this, recursive);
          };
          return Node2;
        })()
      );
      exports.Node = Node;
      var DataNode = (
        /** @class */
        (function(_super) {
          __extends(DataNode2, _super);
          function DataNode2(data) {
            var _this = _super.call(this) || this;
            _this.data = data;
            return _this;
          }
          Object.defineProperty(DataNode2.prototype, "nodeValue", {
            /**
             * Same as {@link data}.
             * [DOM spec](https://dom.spec.whatwg.org)-compatible alias.
             */
            get: function() {
              return this.data;
            },
            set: function(data) {
              this.data = data;
            },
            enumerable: false,
            configurable: true
          });
          return DataNode2;
        })(Node)
      );
      exports.DataNode = DataNode;
      var Text = (
        /** @class */
        (function(_super) {
          __extends(Text2, _super);
          function Text2() {
            var _this = _super !== null && _super.apply(this, arguments) || this;
            _this.type = domelementtype_1.ElementType.Text;
            return _this;
          }
          Object.defineProperty(Text2.prototype, "nodeType", {
            get: function() {
              return 3;
            },
            enumerable: false,
            configurable: true
          });
          return Text2;
        })(DataNode)
      );
      exports.Text = Text;
      var Comment = (
        /** @class */
        (function(_super) {
          __extends(Comment2, _super);
          function Comment2() {
            var _this = _super !== null && _super.apply(this, arguments) || this;
            _this.type = domelementtype_1.ElementType.Comment;
            return _this;
          }
          Object.defineProperty(Comment2.prototype, "nodeType", {
            get: function() {
              return 8;
            },
            enumerable: false,
            configurable: true
          });
          return Comment2;
        })(DataNode)
      );
      exports.Comment = Comment;
      var ProcessingInstruction = (
        /** @class */
        (function(_super) {
          __extends(ProcessingInstruction2, _super);
          function ProcessingInstruction2(name, data) {
            var _this = _super.call(this, data) || this;
            _this.name = name;
            _this.type = domelementtype_1.ElementType.Directive;
            return _this;
          }
          Object.defineProperty(ProcessingInstruction2.prototype, "nodeType", {
            get: function() {
              return 1;
            },
            enumerable: false,
            configurable: true
          });
          return ProcessingInstruction2;
        })(DataNode)
      );
      exports.ProcessingInstruction = ProcessingInstruction;
      var NodeWithChildren = (
        /** @class */
        (function(_super) {
          __extends(NodeWithChildren2, _super);
          function NodeWithChildren2(children2) {
            var _this = _super.call(this) || this;
            _this.children = children2;
            return _this;
          }
          Object.defineProperty(NodeWithChildren2.prototype, "firstChild", {
            // Aliases
            /** First child of the node. */
            get: function() {
              var _a;
              return (_a = this.children[0]) !== null && _a !== void 0 ? _a : null;
            },
            enumerable: false,
            configurable: true
          });
          Object.defineProperty(NodeWithChildren2.prototype, "lastChild", {
            /** Last child of the node. */
            get: function() {
              return this.children.length > 0 ? this.children[this.children.length - 1] : null;
            },
            enumerable: false,
            configurable: true
          });
          Object.defineProperty(NodeWithChildren2.prototype, "childNodes", {
            /**
             * Same as {@link children}.
             * [DOM spec](https://dom.spec.whatwg.org)-compatible alias.
             */
            get: function() {
              return this.children;
            },
            set: function(children2) {
              this.children = children2;
            },
            enumerable: false,
            configurable: true
          });
          return NodeWithChildren2;
        })(Node)
      );
      exports.NodeWithChildren = NodeWithChildren;
      var CDATA = (
        /** @class */
        (function(_super) {
          __extends(CDATA2, _super);
          function CDATA2() {
            var _this = _super !== null && _super.apply(this, arguments) || this;
            _this.type = domelementtype_1.ElementType.CDATA;
            return _this;
          }
          Object.defineProperty(CDATA2.prototype, "nodeType", {
            get: function() {
              return 4;
            },
            enumerable: false,
            configurable: true
          });
          return CDATA2;
        })(NodeWithChildren)
      );
      exports.CDATA = CDATA;
      var Document = (
        /** @class */
        (function(_super) {
          __extends(Document2, _super);
          function Document2() {
            var _this = _super !== null && _super.apply(this, arguments) || this;
            _this.type = domelementtype_1.ElementType.Root;
            return _this;
          }
          Object.defineProperty(Document2.prototype, "nodeType", {
            get: function() {
              return 9;
            },
            enumerable: false,
            configurable: true
          });
          return Document2;
        })(NodeWithChildren)
      );
      exports.Document = Document;
      var Element = (
        /** @class */
        (function(_super) {
          __extends(Element2, _super);
          function Element2(name, attribs, children2, type) {
            if (children2 === void 0) {
              children2 = [];
            }
            if (type === void 0) {
              type = name === "script" ? domelementtype_1.ElementType.Script : name === "style" ? domelementtype_1.ElementType.Style : domelementtype_1.ElementType.Tag;
            }
            var _this = _super.call(this, children2) || this;
            _this.name = name;
            _this.attribs = attribs;
            _this.type = type;
            return _this;
          }
          Object.defineProperty(Element2.prototype, "nodeType", {
            get: function() {
              return 1;
            },
            enumerable: false,
            configurable: true
          });
          Object.defineProperty(Element2.prototype, "tagName", {
            // DOM Level 1 aliases
            /**
             * Same as {@link name}.
             * [DOM spec](https://dom.spec.whatwg.org)-compatible alias.
             */
            get: function() {
              return this.name;
            },
            set: function(name) {
              this.name = name;
            },
            enumerable: false,
            configurable: true
          });
          Object.defineProperty(Element2.prototype, "attributes", {
            get: function() {
              var _this = this;
              return Object.keys(this.attribs).map(function(name) {
                var _a, _b;
                return {
                  name,
                  value: _this.attribs[name],
                  namespace: (_a = _this["x-attribsNamespace"]) === null || _a === void 0 ? void 0 : _a[name],
                  prefix: (_b = _this["x-attribsPrefix"]) === null || _b === void 0 ? void 0 : _b[name]
                };
              });
            },
            enumerable: false,
            configurable: true
          });
          return Element2;
        })(NodeWithChildren)
      );
      exports.Element = Element;
      function isTag(node) {
        return (0, domelementtype_1.isTag)(node);
      }
      exports.isTag = isTag;
      function isCDATA(node) {
        return node.type === domelementtype_1.ElementType.CDATA;
      }
      exports.isCDATA = isCDATA;
      function isText(node) {
        return node.type === domelementtype_1.ElementType.Text;
      }
      exports.isText = isText;
      function isComment(node) {
        return node.type === domelementtype_1.ElementType.Comment;
      }
      exports.isComment = isComment;
      function isDirective(node) {
        return node.type === domelementtype_1.ElementType.Directive;
      }
      exports.isDirective = isDirective;
      function isDocument(node) {
        return node.type === domelementtype_1.ElementType.Root;
      }
      exports.isDocument = isDocument;
      function hasChildren(node) {
        return Object.prototype.hasOwnProperty.call(node, "children");
      }
      exports.hasChildren = hasChildren;
      function cloneNode(node, recursive) {
        if (recursive === void 0) {
          recursive = false;
        }
        var result;
        if (isText(node)) {
          result = new Text(node.data);
        } else if (isComment(node)) {
          result = new Comment(node.data);
        } else if (isTag(node)) {
          var children2 = recursive ? cloneChildren(node.children) : [];
          var clone_1 = new Element(node.name, __assign({}, node.attribs), children2);
          children2.forEach(function(child) {
            return child.parent = clone_1;
          });
          if (node.namespace != null) {
            clone_1.namespace = node.namespace;
          }
          if (node["x-attribsNamespace"]) {
            clone_1["x-attribsNamespace"] = __assign({}, node["x-attribsNamespace"]);
          }
          if (node["x-attribsPrefix"]) {
            clone_1["x-attribsPrefix"] = __assign({}, node["x-attribsPrefix"]);
          }
          result = clone_1;
        } else if (isCDATA(node)) {
          var children2 = recursive ? cloneChildren(node.children) : [];
          var clone_2 = new CDATA(children2);
          children2.forEach(function(child) {
            return child.parent = clone_2;
          });
          result = clone_2;
        } else if (isDocument(node)) {
          var children2 = recursive ? cloneChildren(node.children) : [];
          var clone_3 = new Document(children2);
          children2.forEach(function(child) {
            return child.parent = clone_3;
          });
          if (node["x-mode"]) {
            clone_3["x-mode"] = node["x-mode"];
          }
          result = clone_3;
        } else if (isDirective(node)) {
          var instruction = new ProcessingInstruction(node.name, node.data);
          if (node["x-name"] != null) {
            instruction["x-name"] = node["x-name"];
            instruction["x-publicId"] = node["x-publicId"];
            instruction["x-systemId"] = node["x-systemId"];
          }
          result = instruction;
        } else {
          throw new Error("Not implemented yet: ".concat(node.type));
        }
        result.startIndex = node.startIndex;
        result.endIndex = node.endIndex;
        if (node.sourceCodeLocation != null) {
          result.sourceCodeLocation = node.sourceCodeLocation;
        }
        return result;
      }
      exports.cloneNode = cloneNode;
      function cloneChildren(childs) {
        var children2 = childs.map(function(child) {
          return cloneNode(child, true);
        });
        for (var i = 1; i < children2.length; i++) {
          children2[i].prev = children2[i - 1];
          children2[i - 1].next = children2[i];
        }
        return children2;
      }
    }
  });

  // node_modules/.pnpm/domhandler@5.0.3/node_modules/domhandler/lib/index.js
  var require_lib2 = __commonJS({
    "node_modules/.pnpm/domhandler@5.0.3/node_modules/domhandler/lib/index.js"(exports) {
      "use strict";
      var __createBinding = exports && exports.__createBinding || (Object.create ? (function(o, m, k, k2) {
        if (k2 === void 0) k2 = k;
        var desc = Object.getOwnPropertyDescriptor(m, k);
        if (!desc || ("get" in desc ? !m.__esModule : desc.writable || desc.configurable)) {
          desc = { enumerable: true, get: function() {
            return m[k];
          } };
        }
        Object.defineProperty(o, k2, desc);
      }) : (function(o, m, k, k2) {
        if (k2 === void 0) k2 = k;
        o[k2] = m[k];
      }));
      var __exportStar = exports && exports.__exportStar || function(m, exports2) {
        for (var p in m) if (p !== "default" && !Object.prototype.hasOwnProperty.call(exports2, p)) __createBinding(exports2, m, p);
      };
      Object.defineProperty(exports, "__esModule", { value: true });
      exports.DomHandler = void 0;
      var domelementtype_1 = require_lib();
      var node_js_1 = require_node2();
      __exportStar(require_node2(), exports);
      var defaultOpts = {
        withStartIndices: false,
        withEndIndices: false,
        xmlMode: false
      };
      var DomHandler = (
        /** @class */
        (function() {
          function DomHandler2(callback, options, elementCB) {
            this.dom = [];
            this.root = new node_js_1.Document(this.dom);
            this.done = false;
            this.tagStack = [this.root];
            this.lastNode = null;
            this.parser = null;
            if (typeof options === "function") {
              elementCB = options;
              options = defaultOpts;
            }
            if (typeof callback === "object") {
              options = callback;
              callback = void 0;
            }
            this.callback = callback !== null && callback !== void 0 ? callback : null;
            this.options = options !== null && options !== void 0 ? options : defaultOpts;
            this.elementCB = elementCB !== null && elementCB !== void 0 ? elementCB : null;
          }
          DomHandler2.prototype.onparserinit = function(parser) {
            this.parser = parser;
          };
          DomHandler2.prototype.onreset = function() {
            this.dom = [];
            this.root = new node_js_1.Document(this.dom);
            this.done = false;
            this.tagStack = [this.root];
            this.lastNode = null;
            this.parser = null;
          };
          DomHandler2.prototype.onend = function() {
            if (this.done)
              return;
            this.done = true;
            this.parser = null;
            this.handleCallback(null);
          };
          DomHandler2.prototype.onerror = function(error) {
            this.handleCallback(error);
          };
          DomHandler2.prototype.onclosetag = function() {
            this.lastNode = null;
            var elem = this.tagStack.pop();
            if (this.options.withEndIndices) {
              elem.endIndex = this.parser.endIndex;
            }
            if (this.elementCB)
              this.elementCB(elem);
          };
          DomHandler2.prototype.onopentag = function(name, attribs) {
            var type = this.options.xmlMode ? domelementtype_1.ElementType.Tag : void 0;
            var element = new node_js_1.Element(name, attribs, void 0, type);
            this.addNode(element);
            this.tagStack.push(element);
          };
          DomHandler2.prototype.ontext = function(data) {
            var lastNode = this.lastNode;
            if (lastNode && lastNode.type === domelementtype_1.ElementType.Text) {
              lastNode.data += data;
              if (this.options.withEndIndices) {
                lastNode.endIndex = this.parser.endIndex;
              }
            } else {
              var node = new node_js_1.Text(data);
              this.addNode(node);
              this.lastNode = node;
            }
          };
          DomHandler2.prototype.oncomment = function(data) {
            if (this.lastNode && this.lastNode.type === domelementtype_1.ElementType.Comment) {
              this.lastNode.data += data;
              return;
            }
            var node = new node_js_1.Comment(data);
            this.addNode(node);
            this.lastNode = node;
          };
          DomHandler2.prototype.oncommentend = function() {
            this.lastNode = null;
          };
          DomHandler2.prototype.oncdatastart = function() {
            var text7 = new node_js_1.Text("");
            var node = new node_js_1.CDATA([text7]);
            this.addNode(node);
            text7.parent = node;
            this.lastNode = text7;
          };
          DomHandler2.prototype.oncdataend = function() {
            this.lastNode = null;
          };
          DomHandler2.prototype.onprocessinginstruction = function(name, data) {
            var node = new node_js_1.ProcessingInstruction(name, data);
            this.addNode(node);
          };
          DomHandler2.prototype.handleCallback = function(error) {
            if (typeof this.callback === "function") {
              this.callback(error, this.dom);
            } else if (error) {
              throw error;
            }
          };
          DomHandler2.prototype.addNode = function(node) {
            var parent = this.tagStack[this.tagStack.length - 1];
            var previousSibling = parent.children[parent.children.length - 1];
            if (this.options.withStartIndices) {
              node.startIndex = this.parser.startIndex;
            }
            if (this.options.withEndIndices) {
              node.endIndex = this.parser.endIndex;
            }
            parent.children.push(node);
            if (previousSibling) {
              node.prev = previousSibling;
              previousSibling.next = node;
            }
            node.parent = parent;
            this.lastNode = null;
          };
          return DomHandler2;
        })()
      );
      exports.DomHandler = DomHandler;
      exports.default = DomHandler;
    }
  });

  // node_modules/.pnpm/entities@4.5.0/node_modules/entities/lib/generated/decode-data-html.js
  var require_decode_data_html = __commonJS({
    "node_modules/.pnpm/entities@4.5.0/node_modules/entities/lib/generated/decode-data-html.js"(exports) {
      "use strict";
      Object.defineProperty(exports, "__esModule", { value: true });
      exports.default = new Uint16Array(
        // prettier-ignore
        'ᵁ<Õıʊҝջאٵ۞ޢߖࠏ੊ઑඡ๭༉༦჊ረዡᐕᒝᓃᓟᔥ\0\0\0\0\0\0ᕫᛍᦍᰒᷝ὾⁠↰⊍⏀⏻⑂⠤⤒ⴈ⹈⿎〖㊺㘹㞬㣾㨨㩱㫠㬮ࠀEMabcfglmnoprstu\\bfms¦³¹ÈÏlig耻Æ䃆P耻&䀦cute耻Á䃁reve;䄂Āiyx}rc耻Â䃂;䐐r;쀀𝔄rave耻À䃀pha;䎑acr;䄀d;橓Āgp¡on;䄄f;쀀𝔸plyFunction;恡ing耻Å䃅Ācs¾Ãr;쀀𝒜ign;扔ilde耻Ã䃃ml耻Ä䃄ЀaceforsuåûþėĜĢħĪĀcrêòkslash;或Ŷöø;櫧ed;挆y;䐑ƀcrtąċĔause;戵noullis;愬a;䎒r;쀀𝔅pf;쀀𝔹eve;䋘còēmpeq;扎܀HOacdefhilorsuōőŖƀƞƢƵƷƺǜȕɳɸɾcy;䐧PY耻©䂩ƀcpyŝŢźute;䄆Ā;iŧŨ拒talDifferentialD;慅leys;愭ȀaeioƉƎƔƘron;䄌dil耻Ç䃇rc;䄈nint;戰ot;䄊ĀdnƧƭilla;䂸terDot;䂷òſi;䎧rcleȀDMPTǇǋǑǖot;抙inus;抖lus;投imes;抗oĀcsǢǸkwiseContourIntegral;戲eCurlyĀDQȃȏoubleQuote;思uote;怙ȀlnpuȞȨɇɕonĀ;eȥȦ户;橴ƀgitȯȶȺruent;扡nt;戯ourIntegral;戮ĀfrɌɎ;愂oduct;成nterClockwiseContourIntegral;戳oss;樯cr;쀀𝒞pĀ;Cʄʅ拓ap;才րDJSZacefiosʠʬʰʴʸˋ˗ˡ˦̳ҍĀ;oŹʥtrahd;椑cy;䐂cy;䐅cy;䐏ƀgrsʿ˄ˇger;怡r;憡hv;櫤Āayː˕ron;䄎;䐔lĀ;t˝˞戇a;䎔r;쀀𝔇Āaf˫̧Ācm˰̢riticalȀADGT̖̜̀̆cute;䂴oŴ̋̍;䋙bleAcute;䋝rave;䁠ilde;䋜ond;拄ferentialD;慆Ѱ̽\0\0\0͔͂\0Ѕf;쀀𝔻ƀ;DE͈͉͍䂨ot;惜qual;扐blèCDLRUVͣͲ΂ϏϢϸontourIntegraìȹoɴ͹\0\0ͻ»͉nArrow;懓Āeo·ΤftƀARTΐΖΡrrow;懐ightArrow;懔eåˊngĀLRΫτeftĀARγιrrow;柸ightArrow;柺ightArrow;柹ightĀATϘϞrrow;懒ee;抨pɁϩ\0\0ϯrrow;懑ownArrow;懕erticalBar;戥ǹABLRTaВЪаўѿͼrrowƀ;BUНОТ憓ar;椓pArrow;懵reve;䌑eft˒к\0ц\0ѐightVector;楐eeVector;楞ectorĀ;Bљњ憽ar;楖ightǔѧ\0ѱeeVector;楟ectorĀ;BѺѻ懁ar;楗eeĀ;A҆҇护rrow;憧ĀctҒҗr;쀀𝒟rok;䄐ࠀNTacdfglmopqstuxҽӀӄӋӞӢӧӮӵԡԯԶՒ՝ՠեG;䅊H耻Ð䃐cute耻É䃉ƀaiyӒӗӜron;䄚rc耻Ê䃊;䐭ot;䄖r;쀀𝔈rave耻È䃈ement;戈ĀapӺӾcr;䄒tyɓԆ\0\0ԒmallSquare;旻erySmallSquare;斫ĀgpԦԪon;䄘f;쀀𝔼silon;䎕uĀaiԼՉlĀ;TՂՃ橵ilde;扂librium;懌Āci՗՚r;愰m;橳a;䎗ml耻Ë䃋Āipժկsts;戃onentialE;慇ʀcfiosօֈ֍ֲ׌y;䐤r;쀀𝔉lledɓ֗\0\0֣mallSquare;旼erySmallSquare;斪Ͱֺ\0ֿ\0\0ׄf;쀀𝔽All;戀riertrf;愱cò׋؀JTabcdfgorstר׬ׯ׺؀ؒؖ؛؝أ٬ٲcy;䐃耻>䀾mmaĀ;d׷׸䎓;䏜reve;䄞ƀeiy؇،ؐdil;䄢rc;䄜;䐓ot;䄠r;쀀𝔊;拙pf;쀀𝔾eater̀EFGLSTصلَٖٛ٦qualĀ;Lؾؿ扥ess;招ullEqual;执reater;檢ess;扷lantEqual;橾ilde;扳cr;쀀𝒢;扫ЀAacfiosuڅڋږڛڞڪھۊRDcy;䐪Āctڐڔek;䋇;䁞irc;䄤r;愌lbertSpace;愋ǰگ\0ڲf;愍izontalLine;攀Āctۃۅòکrok;䄦mpńېۘownHumðįqual;扏܀EJOacdfgmnostuۺ۾܃܇܎ܚܞܡܨ݄ݸދޏޕcy;䐕lig;䄲cy;䐁cute耻Í䃍Āiyܓܘrc耻Î䃎;䐘ot;䄰r;愑rave耻Ì䃌ƀ;apܠܯܿĀcgܴܷr;䄪inaryI;慈lieóϝǴ݉\0ݢĀ;eݍݎ戬Āgrݓݘral;戫section;拂isibleĀCTݬݲomma;恣imes;恢ƀgptݿރވon;䄮f;쀀𝕀a;䎙cr;愐ilde;䄨ǫޚ\0ޞcy;䐆l耻Ï䃏ʀcfosuެ޷޼߂ߐĀiyޱ޵rc;䄴;䐙r;쀀𝔍pf;쀀𝕁ǣ߇\0ߌr;쀀𝒥rcy;䐈kcy;䐄΀HJacfosߤߨ߽߬߱ࠂࠈcy;䐥cy;䐌ppa;䎚Āey߶߻dil;䄶;䐚r;쀀𝔎pf;쀀𝕂cr;쀀𝒦րJTaceflmostࠥࠩࠬࡐࡣ঳সে্਷ੇcy;䐉耻<䀼ʀcmnpr࠷࠼ࡁࡄࡍute;䄹bda;䎛g;柪lacetrf;愒r;憞ƀaeyࡗ࡜ࡡron;䄽dil;䄻;䐛Āfsࡨ॰tԀACDFRTUVarࡾࢩࢱࣦ࣠ࣼयज़ΐ४Ānrࢃ࢏gleBracket;柨rowƀ;BR࢙࢚࢞憐ar;懤ightArrow;懆eiling;挈oǵࢷ\0ࣃbleBracket;柦nǔࣈ\0࣒eeVector;楡ectorĀ;Bࣛࣜ懃ar;楙loor;挊ightĀAV࣯ࣵrrow;憔ector;楎Āerँगeƀ;AVउऊऐ抣rrow;憤ector;楚iangleƀ;BEतथऩ抲ar;槏qual;抴pƀDTVषूौownVector;楑eeVector;楠ectorĀ;Bॖॗ憿ar;楘ectorĀ;B॥०憼ar;楒ightáΜs̀EFGLSTॾঋকঝঢভqualGreater;拚ullEqual;扦reater;扶ess;檡lantEqual;橽ilde;扲r;쀀𝔏Ā;eঽা拘ftarrow;懚idot;䄿ƀnpw৔ਖਛgȀLRlr৞৷ਂਐeftĀAR০৬rrow;柵ightArrow;柷ightArrow;柶eftĀarγਊightáοightáϊf;쀀𝕃erĀLRਢਬeftArrow;憙ightArrow;憘ƀchtਾੀੂòࡌ;憰rok;䅁;扪Ѐacefiosuਗ਼੝੠੷੼અઋ઎p;椅y;䐜Ādl੥੯iumSpace;恟lintrf;愳r;쀀𝔐nusPlus;戓pf;쀀𝕄cò੶;䎜ҀJacefostuણધભીଔଙඑ඗ඞcy;䐊cute;䅃ƀaey઴હાron;䅇dil;䅅;䐝ƀgswે૰଎ativeƀMTV૓૟૨ediumSpace;怋hiĀcn૦૘ë૙eryThiî૙tedĀGL૸ଆreaterGreateòٳessLesóੈLine;䀊r;쀀𝔑ȀBnptଢନଷ଺reak;恠BreakingSpace;䂠f;愕ڀ;CDEGHLNPRSTV୕ୖ୪୼஡௫ఄ౞಄ದ೘ൡඅ櫬Āou୛୤ngruent;扢pCap;扭oubleVerticalBar;戦ƀlqxஃஊ஛ement;戉ualĀ;Tஒஓ扠ilde;쀀≂̸ists;戄reater΀;EFGLSTஶஷ஽௉௓௘௥扯qual;扱ullEqual;쀀≧̸reater;쀀≫̸ess;批lantEqual;쀀⩾̸ilde;扵umpń௲௽ownHump;쀀≎̸qual;쀀≏̸eĀfsఊధtTriangleƀ;BEచఛడ拪ar;쀀⧏̸qual;括s̀;EGLSTవశ఼ౄోౘ扮qual;扰reater;扸ess;쀀≪̸lantEqual;쀀⩽̸ilde;扴estedĀGL౨౹reaterGreater;쀀⪢̸essLess;쀀⪡̸recedesƀ;ESಒಓಛ技qual;쀀⪯̸lantEqual;拠ĀeiಫಹverseElement;戌ghtTriangleƀ;BEೋೌ೒拫ar;쀀⧐̸qual;拭ĀquೝഌuareSuĀbp೨೹setĀ;E೰ೳ쀀⊏̸qual;拢ersetĀ;Eഃആ쀀⊐̸qual;拣ƀbcpഓതൎsetĀ;Eഛഞ쀀⊂⃒qual;抈ceedsȀ;ESTലള഻െ抁qual;쀀⪰̸lantEqual;拡ilde;쀀≿̸ersetĀ;E൘൛쀀⊃⃒qual;抉ildeȀ;EFT൮൯൵ൿ扁qual;扄ullEqual;扇ilde;扉erticalBar;戤cr;쀀𝒩ilde耻Ñ䃑;䎝܀Eacdfgmoprstuvලෂ෉෕ෛ෠෧෼ขภยา฿ไlig;䅒cute耻Ó䃓Āiy෎ීrc耻Ô䃔;䐞blac;䅐r;쀀𝔒rave耻Ò䃒ƀaei෮ෲ෶cr;䅌ga;䎩cron;䎟pf;쀀𝕆enCurlyĀDQฎบoubleQuote;怜uote;怘;橔Āclวฬr;쀀𝒪ash耻Ø䃘iŬื฼de耻Õ䃕es;樷ml耻Ö䃖erĀBP๋๠Āar๐๓r;怾acĀek๚๜;揞et;掴arenthesis;揜Ҁacfhilors๿ງຊຏຒດຝະ໼rtialD;戂y;䐟r;쀀𝔓i;䎦;䎠usMinus;䂱Āipຢອncareplanåڝf;愙Ȁ;eio຺ູ໠໤檻cedesȀ;EST່້໏໚扺qual;檯lantEqual;扼ilde;找me;怳Ādp໩໮uct;戏ortionĀ;aȥ໹l;戝Āci༁༆r;쀀𝒫;䎨ȀUfos༑༖༛༟OT耻"䀢r;쀀𝔔pf;愚cr;쀀𝒬؀BEacefhiorsu༾གྷཇའཱིྦྷྪྭ႖ႩႴႾarr;椐G耻®䂮ƀcnrཎནབute;䅔g;柫rĀ;tཛྷཝ憠l;椖ƀaeyཧཬཱron;䅘dil;䅖;䐠Ā;vླྀཹ愜erseĀEUྂྙĀlq྇ྎement;戋uilibrium;懋pEquilibrium;楯r»ཹo;䎡ghtЀACDFTUVa࿁࿫࿳ဢဨၛႇϘĀnr࿆࿒gleBracket;柩rowƀ;BL࿜࿝࿡憒ar;懥eftArrow;懄eiling;按oǵ࿹\0စbleBracket;柧nǔည\0နeeVector;楝ectorĀ;Bဝသ懂ar;楕loor;挋Āerိ၃eƀ;AVဵံြ抢rrow;憦ector;楛iangleƀ;BEၐၑၕ抳ar;槐qual;抵pƀDTVၣၮၸownVector;楏eeVector;楜ectorĀ;Bႂႃ憾ar;楔ectorĀ;B႑႒懀ar;楓Āpuႛ႞f;愝ndImplies;楰ightarrow;懛ĀchႹႼr;愛;憱leDelayed;槴ڀHOacfhimoqstuფჱჷჽᄙᄞᅑᅖᅡᅧᆵᆻᆿĀCcჩხHcy;䐩y;䐨FTcy;䐬cute;䅚ʀ;aeiyᄈᄉᄎᄓᄗ檼ron;䅠dil;䅞rc;䅜;䐡r;쀀𝔖ortȀDLRUᄪᄴᄾᅉownArrow»ОeftArrow»࢚ightArrow»࿝pArrow;憑gma;䎣allCircle;战pf;쀀𝕊ɲᅭ\0\0ᅰt;戚areȀ;ISUᅻᅼᆉᆯ斡ntersection;抓uĀbpᆏᆞsetĀ;Eᆗᆘ抏qual;抑ersetĀ;Eᆨᆩ抐qual;抒nion;抔cr;쀀𝒮ar;拆ȀbcmpᇈᇛሉላĀ;sᇍᇎ拐etĀ;Eᇍᇕqual;抆ĀchᇠህeedsȀ;ESTᇭᇮᇴᇿ扻qual;檰lantEqual;扽ilde;承Tháྌ;我ƀ;esሒሓሣ拑rsetĀ;Eሜም抃qual;抇et»ሓրHRSacfhiorsሾቄ቉ቕ቞ቱቶኟዂወዑORN耻Þ䃞ADE;愢ĀHc቎ቒcy;䐋y;䐦Ābuቚቜ;䀉;䎤ƀaeyብቪቯron;䅤dil;䅢;䐢r;쀀𝔗Āeiቻ኉ǲኀ\0ኇefore;戴a;䎘Ācn኎ኘkSpace;쀀  Space;怉ldeȀ;EFTካኬኲኼ戼qual;扃ullEqual;扅ilde;扈pf;쀀𝕋ipleDot;惛Āctዖዛr;쀀𝒯rok;䅦ૡዷጎጚጦ\0ጬጱ\0\0\0\0\0ጸጽ፷ᎅ\0᏿ᐄᐊᐐĀcrዻጁute耻Ú䃚rĀ;oጇገ憟cir;楉rǣጓ\0጖y;䐎ve;䅬Āiyጞጣrc耻Û䃛;䐣blac;䅰r;쀀𝔘rave耻Ù䃙acr;䅪Ādiፁ፩erĀBPፈ፝Āarፍፐr;䁟acĀekፗፙ;揟et;掵arenthesis;揝onĀ;P፰፱拃lus;抎Āgp፻፿on;䅲f;쀀𝕌ЀADETadps᎕ᎮᎸᏄϨᏒᏗᏳrrowƀ;BDᅐᎠᎤar;椒ownArrow;懅ownArrow;憕quilibrium;楮eeĀ;AᏋᏌ报rrow;憥ownáϳerĀLRᏞᏨeftArrow;憖ightArrow;憗iĀ;lᏹᏺ䏒on;䎥ing;䅮cr;쀀𝒰ilde;䅨ml耻Ü䃜ҀDbcdefosvᐧᐬᐰᐳᐾᒅᒊᒐᒖash;披ar;櫫y;䐒ashĀ;lᐻᐼ抩;櫦Āerᑃᑅ;拁ƀbtyᑌᑐᑺar;怖Ā;iᑏᑕcalȀBLSTᑡᑥᑪᑴar;戣ine;䁼eparator;杘ilde;所ThinSpace;怊r;쀀𝔙pf;쀀𝕍cr;쀀𝒱dash;抪ʀcefosᒧᒬᒱᒶᒼirc;䅴dge;拀r;쀀𝔚pf;쀀𝕎cr;쀀𝒲Ȁfiosᓋᓐᓒᓘr;쀀𝔛;䎞pf;쀀𝕏cr;쀀𝒳ҀAIUacfosuᓱᓵᓹᓽᔄᔏᔔᔚᔠcy;䐯cy;䐇cy;䐮cute耻Ý䃝Āiyᔉᔍrc;䅶;䐫r;쀀𝔜pf;쀀𝕐cr;쀀𝒴ml;䅸ЀHacdefosᔵᔹᔿᕋᕏᕝᕠᕤcy;䐖cute;䅹Āayᕄᕉron;䅽;䐗ot;䅻ǲᕔ\0ᕛoWidtè૙a;䎖r;愨pf;愤cr;쀀𝒵௡ᖃᖊᖐ\0ᖰᖶᖿ\0\0\0\0ᗆᗛᗫᙟ᙭\0ᚕ᚛ᚲᚹ\0ᚾcute耻á䃡reve;䄃̀;Ediuyᖜᖝᖡᖣᖨᖭ戾;쀀∾̳;房rc耻â䃢te肻´̆;䐰lig耻æ䃦Ā;r²ᖺ;쀀𝔞rave耻à䃠ĀepᗊᗖĀfpᗏᗔsym;愵èᗓha;䎱ĀapᗟcĀclᗤᗧr;䄁g;樿ɤᗰ\0\0ᘊʀ;adsvᗺᗻᗿᘁᘇ戧nd;橕;橜lope;橘;橚΀;elmrszᘘᘙᘛᘞᘿᙏᙙ戠;榤e»ᘙsdĀ;aᘥᘦ戡ѡᘰᘲᘴᘶᘸᘺᘼᘾ;榨;榩;榪;榫;榬;榭;榮;榯tĀ;vᙅᙆ戟bĀ;dᙌᙍ抾;榝Āptᙔᙗh;戢»¹arr;捼Āgpᙣᙧon;䄅f;쀀𝕒΀;Eaeiop዁ᙻᙽᚂᚄᚇᚊ;橰cir;橯;扊d;手s;䀧roxĀ;e዁ᚒñᚃing耻å䃥ƀctyᚡᚦᚨr;쀀𝒶;䀪mpĀ;e዁ᚯñʈilde耻ã䃣ml耻ä䃤Āciᛂᛈoninôɲnt;樑ࠀNabcdefiklnoprsu᛭ᛱᜰ᜼ᝃᝈ᝸᝽០៦ᠹᡐᜍ᤽᥈ᥰot;櫭Ācrᛶ᜞kȀcepsᜀᜅᜍᜓong;扌psilon;䏶rime;怵imĀ;e᜚᜛戽q;拍Ŷᜢᜦee;抽edĀ;gᜬᜭ挅e»ᜭrkĀ;t፜᜷brk;掶Āoyᜁᝁ;䐱quo;怞ʀcmprtᝓ᝛ᝡᝤᝨausĀ;eĊĉptyv;榰séᜌnoõēƀahwᝯ᝱ᝳ;䎲;愶een;扬r;쀀𝔟g΀costuvwឍឝឳេ៕៛៞ƀaiuបពរðݠrc;旯p»፱ƀdptឤឨឭot;樀lus;樁imes;樂ɱឹ\0\0ើcup;樆ar;昅riangleĀdu៍្own;施p;斳plus;樄eåᑄåᒭarow;植ƀako៭ᠦᠵĀcn៲ᠣkƀlst៺֫᠂ozenge;槫riangleȀ;dlr᠒᠓᠘᠝斴own;斾eft;旂ight;斸k;搣Ʊᠫ\0ᠳƲᠯ\0ᠱ;斒;斑4;斓ck;斈ĀeoᠾᡍĀ;qᡃᡆ쀀=⃥uiv;쀀≡⃥t;挐Ȁptwxᡙᡞᡧᡬf;쀀𝕓Ā;tᏋᡣom»Ꮜtie;拈؀DHUVbdhmptuvᢅᢖᢪᢻᣗᣛᣬ᣿ᤅᤊᤐᤡȀLRlrᢎᢐᢒᢔ;敗;敔;敖;敓ʀ;DUduᢡᢢᢤᢦᢨ敐;敦;敩;敤;敧ȀLRlrᢳᢵᢷᢹ;敝;敚;敜;教΀;HLRhlrᣊᣋᣍᣏᣑᣓᣕ救;敬;散;敠;敫;敢;敟ox;槉ȀLRlrᣤᣦᣨᣪ;敕;敒;攐;攌ʀ;DUduڽ᣷᣹᣻᣽;敥;敨;攬;攴inus;抟lus;択imes;抠ȀLRlrᤙᤛᤝ᤟;敛;敘;攘;攔΀;HLRhlrᤰᤱᤳᤵᤷ᤻᤹攂;敪;敡;敞;攼;攤;攜Āevģ᥂bar耻¦䂦Ȁceioᥑᥖᥚᥠr;쀀𝒷mi;恏mĀ;e᜚᜜lƀ;bhᥨᥩᥫ䁜;槅sub;柈Ŭᥴ᥾lĀ;e᥹᥺怢t»᥺pƀ;Eeįᦅᦇ;檮Ā;qۜۛೡᦧ\0᧨ᨑᨕᨲ\0ᨷᩐ\0\0᪴\0\0᫁\0\0ᬡᬮ᭍᭒\0᯽\0ᰌƀcpr᦭ᦲ᧝ute;䄇̀;abcdsᦿᧀᧄ᧊᧕᧙戩nd;橄rcup;橉Āau᧏᧒p;橋p;橇ot;橀;쀀∩︀Āeo᧢᧥t;恁îړȀaeiu᧰᧻ᨁᨅǰ᧵\0᧸s;橍on;䄍dil耻ç䃧rc;䄉psĀ;sᨌᨍ橌m;橐ot;䄋ƀdmnᨛᨠᨦil肻¸ƭptyv;榲t脀¢;eᨭᨮ䂢räƲr;쀀𝔠ƀceiᨽᩀᩍy;䑇ckĀ;mᩇᩈ朓ark»ᩈ;䏇r΀;Ecefms᩟᩠ᩢᩫ᪤᪪᪮旋;槃ƀ;elᩩᩪᩭ䋆q;扗eɡᩴ\0\0᪈rrowĀlr᩼᪁eft;憺ight;憻ʀRSacd᪒᪔᪖᪚᪟»ཇ;擈st;抛irc;抚ash;抝nint;樐id;櫯cir;槂ubsĀ;u᪻᪼晣it»᪼ˬ᫇᫔᫺\0ᬊonĀ;eᫍᫎ䀺Ā;qÇÆɭ᫙\0\0᫢aĀ;t᫞᫟䀬;䁀ƀ;fl᫨᫩᫫戁îᅠeĀmx᫱᫶ent»᫩eóɍǧ᫾\0ᬇĀ;dኻᬂot;橭nôɆƀfryᬐᬔᬗ;쀀𝕔oäɔ脀©;sŕᬝr;愗Āaoᬥᬩrr;憵ss;朗Ācuᬲᬷr;쀀𝒸Ābpᬼ᭄Ā;eᭁᭂ櫏;櫑Ā;eᭉᭊ櫐;櫒dot;拯΀delprvw᭠᭬᭷ᮂᮬᯔ᯹arrĀlr᭨᭪;椸;椵ɰ᭲\0\0᭵r;拞c;拟arrĀ;p᭿ᮀ憶;椽̀;bcdosᮏᮐᮖᮡᮥᮨ截rcap;橈Āauᮛᮞp;橆p;橊ot;抍r;橅;쀀∪︀Ȁalrv᮵ᮿᯞᯣrrĀ;mᮼᮽ憷;椼yƀevwᯇᯔᯘqɰᯎ\0\0ᯒreã᭳uã᭵ee;拎edge;拏en耻¤䂤earrowĀlrᯮ᯳eft»ᮀight»ᮽeäᯝĀciᰁᰇoninôǷnt;戱lcty;挭ঀAHabcdefhijlorstuwz᰸᰻᰿ᱝᱩᱵᲊᲞᲬᲷ᳻᳿ᴍᵻᶑᶫᶻ᷆᷍rò΁ar;楥Ȁglrs᱈ᱍ᱒᱔ger;怠eth;愸òᄳhĀ;vᱚᱛ怐»ऊūᱡᱧarow;椏aã̕Āayᱮᱳron;䄏;䐴ƀ;ao̲ᱼᲄĀgrʿᲁr;懊tseq;橷ƀglmᲑᲔᲘ耻°䂰ta;䎴ptyv;榱ĀirᲣᲨsht;楿;쀀𝔡arĀlrᲳᲵ»ࣜ»သʀaegsv᳂͸᳖᳜᳠mƀ;oș᳊᳔ndĀ;ș᳑uit;晦amma;䏝in;拲ƀ;io᳧᳨᳸䃷de脀÷;o᳧ᳰntimes;拇nø᳷cy;䑒cɯᴆ\0\0ᴊrn;挞op;挍ʀlptuwᴘᴝᴢᵉᵕlar;䀤f;쀀𝕕ʀ;emps̋ᴭᴷᴽᵂqĀ;d͒ᴳot;扑inus;戸lus;戔quare;抡blebarwedgåúnƀadhᄮᵝᵧownarrowóᲃarpoonĀlrᵲᵶefôᲴighôᲶŢᵿᶅkaro÷གɯᶊ\0\0ᶎrn;挟op;挌ƀcotᶘᶣᶦĀryᶝᶡ;쀀𝒹;䑕l;槶rok;䄑Ādrᶰᶴot;拱iĀ;fᶺ᠖斿Āah᷀᷃ròЩaòྦangle;榦Āci᷒ᷕy;䑟grarr;柿ऀDacdefglmnopqrstuxḁḉḙḸոḼṉṡṾấắẽỡἪἷὄ὎὚ĀDoḆᴴoôᲉĀcsḎḔute耻é䃩ter;橮ȀaioyḢḧḱḶron;䄛rĀ;cḭḮ扖耻ê䃪lon;払;䑍ot;䄗ĀDrṁṅot;扒;쀀𝔢ƀ;rsṐṑṗ檚ave耻è䃨Ā;dṜṝ檖ot;檘Ȁ;ilsṪṫṲṴ檙nters;揧;愓Ā;dṹṺ檕ot;檗ƀapsẅẉẗcr;䄓tyƀ;svẒẓẕ戅et»ẓpĀ1;ẝẤĳạả;怄;怅怃ĀgsẪẬ;䅋p;怂ĀgpẴẸon;䄙f;쀀𝕖ƀalsỄỎỒrĀ;sỊị拕l;槣us;橱iƀ;lvỚớở䎵on»ớ;䏵ȀcsuvỪỳἋἣĀioữḱrc»Ḯɩỹ\0\0ỻíՈantĀglἂἆtr»ṝess»Ṻƀaeiἒ἖Ἒls;䀽st;扟vĀ;DȵἠD;橸parsl;槥ĀDaἯἳot;打rr;楱ƀcdiἾὁỸr;愯oô͒ĀahὉὋ;䎷耻ð䃰Āmrὓὗl耻ë䃫o;悬ƀcipὡὤὧl;䀡sôծĀeoὬὴctatioîՙnentialåչৡᾒ\0ᾞ\0ᾡᾧ\0\0ῆῌ\0ΐ\0ῦῪ \0 ⁚llingdotseñṄy;䑄male;晀ƀilrᾭᾳ῁lig;耀ﬃɩᾹ\0\0᾽g;耀ﬀig;耀ﬄ;쀀𝔣lig;耀ﬁlig;쀀fjƀaltῙ῜ῡt;晭ig;耀ﬂns;斱of;䆒ǰ΅\0ῳf;쀀𝕗ĀakֿῷĀ;vῼ´拔;櫙artint;樍Āao‌⁕Ācs‑⁒α‚‰‸⁅⁈\0⁐β•‥‧‪‬\0‮耻½䂽;慓耻¼䂼;慕;慙;慛Ƴ‴\0‶;慔;慖ʴ‾⁁\0\0⁃耻¾䂾;慗;慜5;慘ƶ⁌\0⁎;慚;慝8;慞l;恄wn;挢cr;쀀𝒻ࢀEabcdefgijlnorstv₂₉₟₥₰₴⃰⃵⃺⃿℃ℒℸ̗ℾ⅒↞Ā;lٍ₇;檌ƀcmpₐₕ₝ute;䇵maĀ;dₜ᳚䎳;檆reve;䄟Āiy₪₮rc;䄝;䐳ot;䄡Ȁ;lqsؾق₽⃉ƀ;qsؾٌ⃄lanô٥Ȁ;cdl٥⃒⃥⃕c;檩otĀ;o⃜⃝檀Ā;l⃢⃣檂;檄Ā;e⃪⃭쀀⋛︀s;檔r;쀀𝔤Ā;gٳ؛mel;愷cy;䑓Ȁ;Eajٚℌℎℐ;檒;檥;檤ȀEaesℛℝ℩ℴ;扩pĀ;p℣ℤ檊rox»ℤĀ;q℮ℯ檈Ā;q℮ℛim;拧pf;쀀𝕘Āci⅃ⅆr;愊mƀ;el٫ⅎ⅐;檎;檐茀>;cdlqr׮ⅠⅪⅮⅳⅹĀciⅥⅧ;檧r;橺ot;拗Par;榕uest;橼ʀadelsↄⅪ←ٖ↛ǰ↉\0↎proø₞r;楸qĀlqؿ↖lesó₈ií٫Āen↣↭rtneqq;쀀≩︀Å↪ԀAabcefkosy⇄⇇⇱⇵⇺∘∝∯≨≽ròΠȀilmr⇐⇔⇗⇛rsðᒄf»․ilôکĀdr⇠⇤cy;䑊ƀ;cwࣴ⇫⇯ir;楈;憭ar;意irc;䄥ƀalr∁∎∓rtsĀ;u∉∊晥it»∊lip;怦con;抹r;쀀𝔥sĀew∣∩arow;椥arow;椦ʀamopr∺∾≃≞≣rr;懿tht;戻kĀlr≉≓eftarrow;憩ightarrow;憪f;쀀𝕙bar;怕ƀclt≯≴≸r;쀀𝒽asè⇴rok;䄧Ābp⊂⊇ull;恃hen»ᱛૡ⊣\0⊪\0⊸⋅⋎\0⋕⋳\0\0⋸⌢⍧⍢⍿\0⎆⎪⎴cute耻í䃭ƀ;iyݱ⊰⊵rc耻î䃮;䐸Ācx⊼⊿y;䐵cl耻¡䂡ĀfrΟ⋉;쀀𝔦rave耻ì䃬Ȁ;inoܾ⋝⋩⋮Āin⋢⋦nt;樌t;戭fin;槜ta;愩lig;䄳ƀaop⋾⌚⌝ƀcgt⌅⌈⌗r;䄫ƀelpܟ⌏⌓inåގarôܠh;䄱f;抷ed;䆵ʀ;cfotӴ⌬⌱⌽⍁are;愅inĀ;t⌸⌹戞ie;槝doô⌙ʀ;celpݗ⍌⍐⍛⍡al;抺Āgr⍕⍙eróᕣã⍍arhk;樗rod;樼Ȁcgpt⍯⍲⍶⍻y;䑑on;䄯f;쀀𝕚a;䎹uest耻¿䂿Āci⎊⎏r;쀀𝒾nʀ;EdsvӴ⎛⎝⎡ӳ;拹ot;拵Ā;v⎦⎧拴;拳Ā;iݷ⎮lde;䄩ǫ⎸\0⎼cy;䑖l耻ï䃯̀cfmosu⏌⏗⏜⏡⏧⏵Āiy⏑⏕rc;䄵;䐹r;쀀𝔧ath;䈷pf;쀀𝕛ǣ⏬\0⏱r;쀀𝒿rcy;䑘kcy;䑔Ѐacfghjos␋␖␢␧␭␱␵␻ppaĀ;v␓␔䎺;䏰Āey␛␠dil;䄷;䐺r;쀀𝔨reen;䄸cy;䑅cy;䑜pf;쀀𝕜cr;쀀𝓀஀ABEHabcdefghjlmnoprstuv⑰⒁⒆⒍⒑┎┽╚▀♎♞♥♹♽⚚⚲⛘❝❨➋⟀⠁⠒ƀart⑷⑺⑼rò৆òΕail;椛arr;椎Ā;gঔ⒋;檋ar;楢ॣ⒥\0⒪\0⒱\0\0\0\0\0⒵Ⓔ\0ⓆⓈⓍ\0⓹ute;䄺mptyv;榴raîࡌbda;䎻gƀ;dlࢎⓁⓃ;榑åࢎ;檅uo耻«䂫rЀ;bfhlpst࢙ⓞⓦⓩ⓫⓮⓱⓵Ā;f࢝ⓣs;椟s;椝ë≒p;憫l;椹im;楳l;憢ƀ;ae⓿─┄檫il;椙Ā;s┉┊檭;쀀⪭︀ƀabr┕┙┝rr;椌rk;杲Āak┢┬cĀek┨┪;䁻;䁛Āes┱┳;榋lĀdu┹┻;榏;榍Ȁaeuy╆╋╖╘ron;䄾Ādi═╔il;䄼ìࢰâ┩;䐻Ȁcqrs╣╦╭╽a;椶uoĀ;rนᝆĀdu╲╷har;楧shar;楋h;憲ʀ;fgqs▋▌উ◳◿扤tʀahlrt▘▤▷◂◨rrowĀ;t࢙□aé⓶arpoonĀdu▯▴own»њp»०eftarrows;懇ightƀahs◍◖◞rrowĀ;sࣴࢧarpoonó྘quigarro÷⇰hreetimes;拋ƀ;qs▋ও◺lanôবʀ;cdgsব☊☍☝☨c;檨otĀ;o☔☕橿Ā;r☚☛檁;檃Ā;e☢☥쀀⋚︀s;檓ʀadegs☳☹☽♉♋pproøⓆot;拖qĀgq♃♅ôউgtò⒌ôছiíলƀilr♕࣡♚sht;楼;쀀𝔩Ā;Eজ♣;檑š♩♶rĀdu▲♮Ā;l॥♳;楪lk;斄cy;䑙ʀ;achtੈ⚈⚋⚑⚖rò◁orneòᴈard;楫ri;旺Āio⚟⚤dot;䅀ustĀ;a⚬⚭掰che»⚭ȀEaes⚻⚽⛉⛔;扨pĀ;p⛃⛄檉rox»⛄Ā;q⛎⛏檇Ā;q⛎⚻im;拦Ѐabnoptwz⛩⛴⛷✚✯❁❇❐Ānr⛮⛱g;柬r;懽rëࣁgƀlmr⛿✍✔eftĀar০✇ightá৲apsto;柼ightá৽parrowĀlr✥✩efô⓭ight;憬ƀafl✶✹✽r;榅;쀀𝕝us;樭imes;樴š❋❏st;戗áፎƀ;ef❗❘᠀旊nge»❘arĀ;l❤❥䀨t;榓ʀachmt❳❶❼➅➇ròࢨorneòᶌarĀ;d྘➃;業;怎ri;抿̀achiqt➘➝ੀ➢➮➻quo;怹r;쀀𝓁mƀ;egল➪➬;檍;檏Ābu┪➳oĀ;rฟ➹;怚rok;䅂萀<;cdhilqrࠫ⟒☹⟜⟠⟥⟪⟰Āci⟗⟙;檦r;橹reå◲mes;拉arr;楶uest;橻ĀPi⟵⟹ar;榖ƀ;ef⠀भ᠛旃rĀdu⠇⠍shar;楊har;楦Āen⠗⠡rtneqq;쀀≨︀Å⠞܀Dacdefhilnopsu⡀⡅⢂⢎⢓⢠⢥⢨⣚⣢⣤ઃ⣳⤂Dot;戺Ȁclpr⡎⡒⡣⡽r耻¯䂯Āet⡗⡙;時Ā;e⡞⡟朠se»⡟Ā;sျ⡨toȀ;dluျ⡳⡷⡻owîҌefôएðᏑker;斮Āoy⢇⢌mma;権;䐼ash;怔asuredangle»ᘦr;쀀𝔪o;愧ƀcdn⢯⢴⣉ro耻µ䂵Ȁ;acdᑤ⢽⣀⣄sôᚧir;櫰ot肻·Ƶusƀ;bd⣒ᤃ⣓戒Ā;uᴼ⣘;横ţ⣞⣡p;櫛ò−ðઁĀdp⣩⣮els;抧f;쀀𝕞Āct⣸⣽r;쀀𝓂pos»ᖝƀ;lm⤉⤊⤍䎼timap;抸ఀGLRVabcdefghijlmoprstuvw⥂⥓⥾⦉⦘⧚⧩⨕⨚⩘⩝⪃⪕⪤⪨⬄⬇⭄⭿⮮ⰴⱧⱼ⳩Āgt⥇⥋;쀀⋙̸Ā;v⥐௏쀀≫⃒ƀelt⥚⥲⥶ftĀar⥡⥧rrow;懍ightarrow;懎;쀀⋘̸Ā;v⥻ే쀀≪⃒ightarrow;懏ĀDd⦎⦓ash;抯ash;抮ʀbcnpt⦣⦧⦬⦱⧌la»˞ute;䅄g;쀀∠⃒ʀ;Eiop඄⦼⧀⧅⧈;쀀⩰̸d;쀀≋̸s;䅉roø඄urĀ;a⧓⧔普lĀ;s⧓ସǳ⧟\0⧣p肻 ଷmpĀ;e௹ఀʀaeouy⧴⧾⨃⨐⨓ǰ⧹\0⧻;橃on;䅈dil;䅆ngĀ;dൾ⨊ot;쀀⩭̸p;橂;䐽ash;怓΀;Aadqsxஒ⨩⨭⨻⩁⩅⩐rr;懗rĀhr⨳⨶k;椤Ā;oᏲᏰot;쀀≐̸uiöୣĀei⩊⩎ar;椨í஘istĀ;s஠டr;쀀𝔫ȀEest௅⩦⩹⩼ƀ;qs஼⩭௡ƀ;qs஼௅⩴lanô௢ií௪Ā;rஶ⪁»ஷƀAap⪊⪍⪑rò⥱rr;憮ar;櫲ƀ;svྍ⪜ྌĀ;d⪡⪢拼;拺cy;䑚΀AEadest⪷⪺⪾⫂⫅⫶⫹rò⥦;쀀≦̸rr;憚r;急Ȁ;fqs఻⫎⫣⫯tĀar⫔⫙rro÷⫁ightarro÷⪐ƀ;qs఻⪺⫪lanôౕĀ;sౕ⫴»శiíౝĀ;rవ⫾iĀ;eచథiäඐĀpt⬌⬑f;쀀𝕟膀¬;in⬙⬚⬶䂬nȀ;Edvஉ⬤⬨⬮;쀀⋹̸ot;쀀⋵̸ǡஉ⬳⬵;拷;拶iĀ;vಸ⬼ǡಸ⭁⭃;拾;拽ƀaor⭋⭣⭩rȀ;ast୻⭕⭚⭟lleì୻l;쀀⫽⃥;쀀∂̸lint;樔ƀ;ceಒ⭰⭳uåಥĀ;cಘ⭸Ā;eಒ⭽ñಘȀAait⮈⮋⮝⮧rò⦈rrƀ;cw⮔⮕⮙憛;쀀⤳̸;쀀↝̸ghtarrow»⮕riĀ;eೋೖ΀chimpqu⮽⯍⯙⬄୸⯤⯯Ȁ;cerല⯆ഷ⯉uå൅;쀀𝓃ortɭ⬅\0\0⯖ará⭖mĀ;e൮⯟Ā;q൴൳suĀbp⯫⯭å೸åഋƀbcp⯶ⰑⰙȀ;Ees⯿ⰀഢⰄ抄;쀀⫅̸etĀ;eഛⰋqĀ;qണⰀcĀ;eലⰗñസȀ;EesⰢⰣൟⰧ抅;쀀⫆̸etĀ;e൘ⰮqĀ;qൠⰣȀgilrⰽⰿⱅⱇìௗlde耻ñ䃱çృiangleĀlrⱒⱜeftĀ;eచⱚñదightĀ;eೋⱥñ೗Ā;mⱬⱭ䎽ƀ;esⱴⱵⱹ䀣ro;愖p;怇ҀDHadgilrsⲏⲔⲙⲞⲣⲰⲶⳓⳣash;抭arr;椄p;쀀≍⃒ash;抬ĀetⲨⲬ;쀀≥⃒;쀀>⃒nfin;槞ƀAetⲽⳁⳅrr;椂;쀀≤⃒Ā;rⳊⳍ쀀<⃒ie;쀀⊴⃒ĀAtⳘⳜrr;椃rie;쀀⊵⃒im;쀀∼⃒ƀAan⳰⳴ⴂrr;懖rĀhr⳺⳽k;椣Ā;oᏧᏥear;椧ቓ᪕\0\0\0\0\0\0\0\0\0\0\0\0\0ⴭ\0ⴸⵈⵠⵥ⵲ⶄᬇ\0\0ⶍⶫ\0ⷈⷎ\0ⷜ⸙⸫⸾⹃Ācsⴱ᪗ute耻ó䃳ĀiyⴼⵅrĀ;c᪞ⵂ耻ô䃴;䐾ʀabios᪠ⵒⵗǈⵚlac;䅑v;樸old;榼lig;䅓Ācr⵩⵭ir;榿;쀀𝔬ͯ⵹\0\0⵼\0ⶂn;䋛ave耻ò䃲;槁Ābmⶈ෴ar;榵Ȁacitⶕ⶘ⶥⶨrò᪀Āir⶝ⶠr;榾oss;榻nå๒;槀ƀaeiⶱⶵⶹcr;䅍ga;䏉ƀcdnⷀⷅǍron;䎿;榶pf;쀀𝕠ƀaelⷔ⷗ǒr;榷rp;榹΀;adiosvⷪⷫⷮ⸈⸍⸐⸖戨rò᪆Ȁ;efmⷷⷸ⸂⸅橝rĀ;oⷾⷿ愴f»ⷿ耻ª䂪耻º䂺gof;抶r;橖lope;橗;橛ƀclo⸟⸡⸧ò⸁ash耻ø䃸l;折iŬⸯ⸴de耻õ䃵esĀ;aǛ⸺s;樶ml耻ö䃶bar;挽ૡ⹞\0⹽\0⺀⺝\0⺢⺹\0\0⻋ຜ\0⼓\0\0⼫⾼\0⿈rȀ;astЃ⹧⹲຅脀¶;l⹭⹮䂶leìЃɩ⹸\0\0⹻m;櫳;櫽y;䐿rʀcimpt⺋⺏⺓ᡥ⺗nt;䀥od;䀮il;怰enk;怱r;쀀𝔭ƀimo⺨⺰⺴Ā;v⺭⺮䏆;䏕maô੶ne;明ƀ;tv⺿⻀⻈䏀chfork»´;䏖Āau⻏⻟nĀck⻕⻝kĀ;h⇴⻛;愎ö⇴sҀ;abcdemst⻳⻴ᤈ⻹⻽⼄⼆⼊⼎䀫cir;樣ir;樢Āouᵀ⼂;樥;橲n肻±ຝim;樦wo;樧ƀipu⼙⼠⼥ntint;樕f;쀀𝕡nd耻£䂣Ԁ;Eaceinosu່⼿⽁⽄⽇⾁⾉⾒⽾⾶;檳p;檷uå໙Ā;c໎⽌̀;acens່⽙⽟⽦⽨⽾pproø⽃urlyeñ໙ñ໎ƀaes⽯⽶⽺pprox;檹qq;檵im;拨iíໟmeĀ;s⾈ຮ怲ƀEas⽸⾐⽺ð⽵ƀdfp໬⾙⾯ƀals⾠⾥⾪lar;挮ine;挒urf;挓Ā;t໻⾴ï໻rel;抰Āci⿀⿅r;쀀𝓅;䏈ncsp;怈̀fiopsu⿚⋢⿟⿥⿫⿱r;쀀𝔮pf;쀀𝕢rime;恗cr;쀀𝓆ƀaeo⿸〉〓tĀei⿾々rnionóڰnt;樖stĀ;e【】䀿ñἙô༔઀ABHabcdefhilmnoprstux぀けさすムㄎㄫㅇㅢㅲㆎ㈆㈕㈤㈩㉘㉮㉲㊐㊰㊷ƀartぇおがròႳòϝail;検aròᱥar;楤΀cdenqrtとふへみわゔヌĀeuねぱ;쀀∽̱te;䅕iãᅮmptyv;榳gȀ;del࿑らるろ;榒;榥å࿑uo耻»䂻rր;abcfhlpstw࿜ガクシスゼゾダッデナp;極Ā;f࿠ゴs;椠;椳s;椞ë≝ð✮l;楅im;楴l;憣;憝Āaiパフil;椚oĀ;nホボ戶aló༞ƀabrョリヮrò៥rk;杳ĀakンヽcĀekヹ・;䁽;䁝Āes㄂㄄;榌lĀduㄊㄌ;榎;榐Ȁaeuyㄗㄜㄧㄩron;䅙Ādiㄡㄥil;䅗ì࿲âヺ;䑀Ȁclqsㄴㄷㄽㅄa;椷dhar;楩uoĀ;rȎȍh;憳ƀacgㅎㅟངlȀ;ipsླྀㅘㅛႜnåႻarôྩt;断ƀilrㅩဣㅮsht;楽;쀀𝔯ĀaoㅷㆆrĀduㅽㅿ»ѻĀ;l႑ㆄ;楬Ā;vㆋㆌ䏁;䏱ƀgns㆕ㇹㇼht̀ahlrstㆤㆰ㇂㇘㇤㇮rrowĀ;t࿜ㆭaéトarpoonĀduㆻㆿowîㅾp»႒eftĀah㇊㇐rrowó࿪arpoonóՑightarrows;應quigarro÷ニhreetimes;拌g;䋚ingdotseñἲƀahm㈍㈐㈓rò࿪aòՑ;怏oustĀ;a㈞㈟掱che»㈟mid;櫮Ȁabpt㈲㈽㉀㉒Ānr㈷㈺g;柭r;懾rëဃƀafl㉇㉊㉎r;榆;쀀𝕣us;樮imes;樵Āap㉝㉧rĀ;g㉣㉤䀩t;榔olint;樒arò㇣Ȁachq㉻㊀Ⴜ㊅quo;怺r;쀀𝓇Ābu・㊊oĀ;rȔȓƀhir㊗㊛㊠reåㇸmes;拊iȀ;efl㊪ၙᠡ㊫方tri;槎luhar;楨;愞ൡ㋕㋛㋟㌬㌸㍱\0㍺㎤\0\0㏬㏰\0㐨㑈㑚㒭㒱㓊㓱\0㘖\0\0㘳cute;䅛quï➺Ԁ;Eaceinpsyᇭ㋳㋵㋿㌂㌋㌏㌟㌦㌩;檴ǰ㋺\0㋼;檸on;䅡uåᇾĀ;dᇳ㌇il;䅟rc;䅝ƀEas㌖㌘㌛;檶p;檺im;择olint;樓iíሄ;䑁otƀ;be㌴ᵇ㌵担;橦΀Aacmstx㍆㍊㍗㍛㍞㍣㍭rr;懘rĀhr㍐㍒ë∨Ā;oਸ਼਴t耻§䂧i;䀻war;椩mĀin㍩ðnuóñt;朶rĀ;o㍶⁕쀀𝔰Ȁacoy㎂㎆㎑㎠rp;景Āhy㎋㎏cy;䑉;䑈rtɭ㎙\0\0㎜iäᑤaraì⹯耻­䂭Āgm㎨㎴maƀ;fv㎱㎲㎲䏃;䏂Ѐ;deglnprካ㏅㏉㏎㏖㏞㏡㏦ot;橪Ā;q኱ኰĀ;E㏓㏔檞;檠Ā;E㏛㏜檝;檟e;扆lus;樤arr;楲aròᄽȀaeit㏸㐈㐏㐗Āls㏽㐄lsetmé㍪hp;樳parsl;槤Ādlᑣ㐔e;挣Ā;e㐜㐝檪Ā;s㐢㐣檬;쀀⪬︀ƀflp㐮㐳㑂tcy;䑌Ā;b㐸㐹䀯Ā;a㐾㐿槄r;挿f;쀀𝕤aĀdr㑍ЂesĀ;u㑔㑕晠it»㑕ƀcsu㑠㑹㒟Āau㑥㑯pĀ;sᆈ㑫;쀀⊓︀pĀ;sᆴ㑵;쀀⊔︀uĀbp㑿㒏ƀ;esᆗᆜ㒆etĀ;eᆗ㒍ñᆝƀ;esᆨᆭ㒖etĀ;eᆨ㒝ñᆮƀ;afᅻ㒦ְrť㒫ֱ»ᅼaròᅈȀcemt㒹㒾㓂㓅r;쀀𝓈tmîñiì㐕aræᆾĀar㓎㓕rĀ;f㓔ឿ昆Āan㓚㓭ightĀep㓣㓪psiloîỠhé⺯s»⡒ʀbcmnp㓻㕞ሉ㖋㖎Ҁ;Edemnprs㔎㔏㔑㔕㔞㔣㔬㔱㔶抂;櫅ot;檽Ā;dᇚ㔚ot;櫃ult;櫁ĀEe㔨㔪;櫋;把lus;檿arr;楹ƀeiu㔽㕒㕕tƀ;en㔎㕅㕋qĀ;qᇚ㔏eqĀ;q㔫㔨m;櫇Ābp㕚㕜;櫕;櫓c̀;acensᇭ㕬㕲㕹㕻㌦pproø㋺urlyeñᇾñᇳƀaes㖂㖈㌛pproø㌚qñ㌗g;晪ڀ123;Edehlmnps㖩㖬㖯ሜ㖲㖴㗀㗉㗕㗚㗟㗨㗭耻¹䂹耻²䂲耻³䂳;櫆Āos㖹㖼t;檾ub;櫘Ā;dሢ㗅ot;櫄sĀou㗏㗒l;柉b;櫗arr;楻ult;櫂ĀEe㗤㗦;櫌;抋lus;櫀ƀeiu㗴㘉㘌tƀ;enሜ㗼㘂qĀ;qሢ㖲eqĀ;q㗧㗤m;櫈Ābp㘑㘓;櫔;櫖ƀAan㘜㘠㘭rr;懙rĀhr㘦㘨ë∮Ā;oਫ਩war;椪lig耻ß䃟௡㙑㙝㙠ዎ㙳㙹\0㙾㛂\0\0\0\0\0㛛㜃\0㜉㝬\0\0\0㞇ɲ㙖\0\0㙛get;挖;䏄rë๟ƀaey㙦㙫㙰ron;䅥dil;䅣;䑂lrec;挕r;쀀𝔱Ȁeiko㚆㚝㚵㚼ǲ㚋\0㚑eĀ4fኄኁaƀ;sv㚘㚙㚛䎸ym;䏑Ācn㚢㚲kĀas㚨㚮pproø዁im»ኬsðኞĀas㚺㚮ð዁rn耻þ䃾Ǭ̟㛆⋧es膀×;bd㛏㛐㛘䃗Ā;aᤏ㛕r;樱;樰ƀeps㛡㛣㜀á⩍Ȁ;bcf҆㛬㛰㛴ot;挶ir;櫱Ā;o㛹㛼쀀𝕥rk;櫚á㍢rime;怴ƀaip㜏㜒㝤dåቈ΀adempst㜡㝍㝀㝑㝗㝜㝟ngleʀ;dlqr㜰㜱㜶㝀㝂斵own»ᶻeftĀ;e⠀㜾ñम;扜ightĀ;e㊪㝋ñၚot;旬inus;樺lus;樹b;槍ime;樻ezium;揢ƀcht㝲㝽㞁Āry㝷㝻;쀀𝓉;䑆cy;䑛rok;䅧Āio㞋㞎xô᝷headĀlr㞗㞠eftarro÷ࡏightarrow»ཝऀAHabcdfghlmoprstuw㟐㟓㟗㟤㟰㟼㠎㠜㠣㠴㡑㡝㡫㢩㣌㣒㣪㣶ròϭar;楣Ācr㟜㟢ute耻ú䃺òᅐrǣ㟪\0㟭y;䑞ve;䅭Āiy㟵㟺rc耻û䃻;䑃ƀabh㠃㠆㠋ròᎭlac;䅱aòᏃĀir㠓㠘sht;楾;쀀𝔲rave耻ù䃹š㠧㠱rĀlr㠬㠮»ॗ»ႃlk;斀Āct㠹㡍ɯ㠿\0\0㡊rnĀ;e㡅㡆挜r»㡆op;挏ri;旸Āal㡖㡚cr;䅫肻¨͉Āgp㡢㡦on;䅳f;쀀𝕦̀adhlsuᅋ㡸㡽፲㢑㢠ownáᎳarpoonĀlr㢈㢌efô㠭ighô㠯iƀ;hl㢙㢚㢜䏅»ᏺon»㢚parrows;懈ƀcit㢰㣄㣈ɯ㢶\0\0㣁rnĀ;e㢼㢽挝r»㢽op;挎ng;䅯ri;旹cr;쀀𝓊ƀdir㣙㣝㣢ot;拰lde;䅩iĀ;f㜰㣨»᠓Āam㣯㣲rò㢨l耻ü䃼angle;榧ހABDacdeflnoprsz㤜㤟㤩㤭㦵㦸㦽㧟㧤㧨㧳㧹㧽㨁㨠ròϷarĀ;v㤦㤧櫨;櫩asèϡĀnr㤲㤷grt;榜΀eknprst㓣㥆㥋㥒㥝㥤㦖appá␕othinçẖƀhir㓫⻈㥙opô⾵Ā;hᎷ㥢ïㆍĀiu㥩㥭gmá㎳Ābp㥲㦄setneqĀ;q㥽㦀쀀⊊︀;쀀⫋︀setneqĀ;q㦏㦒쀀⊋︀;쀀⫌︀Āhr㦛㦟etá㚜iangleĀlr㦪㦯eft»थight»ၑy;䐲ash»ံƀelr㧄㧒㧗ƀ;beⷪ㧋㧏ar;抻q;扚lip;拮Ābt㧜ᑨaòᑩr;쀀𝔳tré㦮suĀbp㧯㧱»ജ»൙pf;쀀𝕧roð໻tré㦴Ācu㨆㨋r;쀀𝓋Ābp㨐㨘nĀEe㦀㨖»㥾nĀEe㦒㨞»㦐igzag;榚΀cefoprs㨶㨻㩖㩛㩔㩡㩪irc;䅵Ādi㩀㩑Ābg㩅㩉ar;機eĀ;qᗺ㩏;扙erp;愘r;쀀𝔴pf;쀀𝕨Ā;eᑹ㩦atèᑹcr;쀀𝓌ૣណ㪇\0㪋\0㪐㪛\0\0㪝㪨㪫㪯\0\0㫃㫎\0㫘ៜ៟tré៑r;쀀𝔵ĀAa㪔㪗ròσrò৶;䎾ĀAa㪡㪤ròθrò৫að✓is;拻ƀdptឤ㪵㪾Āfl㪺ឩ;쀀𝕩imåឲĀAa㫇㫊ròώròਁĀcq㫒ីr;쀀𝓍Āpt៖㫜ré។Ѐacefiosu㫰㫽㬈㬌㬑㬕㬛㬡cĀuy㫶㫻te耻ý䃽;䑏Āiy㬂㬆rc;䅷;䑋n耻¥䂥r;쀀𝔶cy;䑗pf;쀀𝕪cr;쀀𝓎Ācm㬦㬩y;䑎l耻ÿ䃿Ԁacdefhiosw㭂㭈㭔㭘㭤㭩㭭㭴㭺㮀cute;䅺Āay㭍㭒ron;䅾;䐷ot;䅼Āet㭝㭡træᕟa;䎶r;쀀𝔷cy;䐶grarr;懝pf;쀀𝕫cr;쀀𝓏Ājn㮅㮇;怍j;怌'.split("").map(function(c) {
          return c.charCodeAt(0);
        })
      );
    }
  });

  // node_modules/.pnpm/entities@4.5.0/node_modules/entities/lib/generated/decode-data-xml.js
  var require_decode_data_xml = __commonJS({
    "node_modules/.pnpm/entities@4.5.0/node_modules/entities/lib/generated/decode-data-xml.js"(exports) {
      "use strict";
      Object.defineProperty(exports, "__esModule", { value: true });
      exports.default = new Uint16Array(
        // prettier-ignore
        "Ȁaglq	\x1Bɭ\0\0p;䀦os;䀧t;䀾t;䀼uot;䀢".split("").map(function(c) {
          return c.charCodeAt(0);
        })
      );
    }
  });

  // node_modules/.pnpm/entities@4.5.0/node_modules/entities/lib/decode_codepoint.js
  var require_decode_codepoint = __commonJS({
    "node_modules/.pnpm/entities@4.5.0/node_modules/entities/lib/decode_codepoint.js"(exports) {
      "use strict";
      var _a;
      Object.defineProperty(exports, "__esModule", { value: true });
      exports.replaceCodePoint = exports.fromCodePoint = void 0;
      var decodeMap = /* @__PURE__ */ new Map([
        [0, 65533],
        // C1 Unicode control character reference replacements
        [128, 8364],
        [130, 8218],
        [131, 402],
        [132, 8222],
        [133, 8230],
        [134, 8224],
        [135, 8225],
        [136, 710],
        [137, 8240],
        [138, 352],
        [139, 8249],
        [140, 338],
        [142, 381],
        [145, 8216],
        [146, 8217],
        [147, 8220],
        [148, 8221],
        [149, 8226],
        [150, 8211],
        [151, 8212],
        [152, 732],
        [153, 8482],
        [154, 353],
        [155, 8250],
        [156, 339],
        [158, 382],
        [159, 376]
      ]);
      exports.fromCodePoint = // eslint-disable-next-line @typescript-eslint/no-unnecessary-condition, node/no-unsupported-features/es-builtins
      (_a = String.fromCodePoint) !== null && _a !== void 0 ? _a : function(codePoint) {
        var output = "";
        if (codePoint > 65535) {
          codePoint -= 65536;
          output += String.fromCharCode(codePoint >>> 10 & 1023 | 55296);
          codePoint = 56320 | codePoint & 1023;
        }
        output += String.fromCharCode(codePoint);
        return output;
      };
      function replaceCodePoint(codePoint) {
        var _a2;
        if (codePoint >= 55296 && codePoint <= 57343 || codePoint > 1114111) {
          return 65533;
        }
        return (_a2 = decodeMap.get(codePoint)) !== null && _a2 !== void 0 ? _a2 : codePoint;
      }
      exports.replaceCodePoint = replaceCodePoint;
      function decodeCodePoint(codePoint) {
        return (0, exports.fromCodePoint)(replaceCodePoint(codePoint));
      }
      exports.default = decodeCodePoint;
    }
  });

  // node_modules/.pnpm/entities@4.5.0/node_modules/entities/lib/decode.js
  var require_decode = __commonJS({
    "node_modules/.pnpm/entities@4.5.0/node_modules/entities/lib/decode.js"(exports) {
      "use strict";
      var __createBinding = exports && exports.__createBinding || (Object.create ? (function(o, m, k, k2) {
        if (k2 === void 0) k2 = k;
        var desc = Object.getOwnPropertyDescriptor(m, k);
        if (!desc || ("get" in desc ? !m.__esModule : desc.writable || desc.configurable)) {
          desc = { enumerable: true, get: function() {
            return m[k];
          } };
        }
        Object.defineProperty(o, k2, desc);
      }) : (function(o, m, k, k2) {
        if (k2 === void 0) k2 = k;
        o[k2] = m[k];
      }));
      var __setModuleDefault = exports && exports.__setModuleDefault || (Object.create ? (function(o, v) {
        Object.defineProperty(o, "default", { enumerable: true, value: v });
      }) : function(o, v) {
        o["default"] = v;
      });
      var __importStar = exports && exports.__importStar || function(mod) {
        if (mod && mod.__esModule) return mod;
        var result = {};
        if (mod != null) {
          for (var k in mod) if (k !== "default" && Object.prototype.hasOwnProperty.call(mod, k)) __createBinding(result, mod, k);
        }
        __setModuleDefault(result, mod);
        return result;
      };
      var __importDefault = exports && exports.__importDefault || function(mod) {
        return mod && mod.__esModule ? mod : { "default": mod };
      };
      Object.defineProperty(exports, "__esModule", { value: true });
      exports.decodeXML = exports.decodeHTMLStrict = exports.decodeHTMLAttribute = exports.decodeHTML = exports.determineBranch = exports.EntityDecoder = exports.DecodingMode = exports.BinTrieFlags = exports.fromCodePoint = exports.replaceCodePoint = exports.decodeCodePoint = exports.xmlDecodeTree = exports.htmlDecodeTree = void 0;
      var decode_data_html_js_1 = __importDefault(require_decode_data_html());
      exports.htmlDecodeTree = decode_data_html_js_1.default;
      var decode_data_xml_js_1 = __importDefault(require_decode_data_xml());
      exports.xmlDecodeTree = decode_data_xml_js_1.default;
      var decode_codepoint_js_1 = __importStar(require_decode_codepoint());
      exports.decodeCodePoint = decode_codepoint_js_1.default;
      var decode_codepoint_js_2 = require_decode_codepoint();
      Object.defineProperty(exports, "replaceCodePoint", { enumerable: true, get: function() {
        return decode_codepoint_js_2.replaceCodePoint;
      } });
      Object.defineProperty(exports, "fromCodePoint", { enumerable: true, get: function() {
        return decode_codepoint_js_2.fromCodePoint;
      } });
      var CharCodes;
      (function(CharCodes2) {
        CharCodes2[CharCodes2["NUM"] = 35] = "NUM";
        CharCodes2[CharCodes2["SEMI"] = 59] = "SEMI";
        CharCodes2[CharCodes2["EQUALS"] = 61] = "EQUALS";
        CharCodes2[CharCodes2["ZERO"] = 48] = "ZERO";
        CharCodes2[CharCodes2["NINE"] = 57] = "NINE";
        CharCodes2[CharCodes2["LOWER_A"] = 97] = "LOWER_A";
        CharCodes2[CharCodes2["LOWER_F"] = 102] = "LOWER_F";
        CharCodes2[CharCodes2["LOWER_X"] = 120] = "LOWER_X";
        CharCodes2[CharCodes2["LOWER_Z"] = 122] = "LOWER_Z";
        CharCodes2[CharCodes2["UPPER_A"] = 65] = "UPPER_A";
        CharCodes2[CharCodes2["UPPER_F"] = 70] = "UPPER_F";
        CharCodes2[CharCodes2["UPPER_Z"] = 90] = "UPPER_Z";
      })(CharCodes || (CharCodes = {}));
      var TO_LOWER_BIT = 32;
      var BinTrieFlags;
      (function(BinTrieFlags2) {
        BinTrieFlags2[BinTrieFlags2["VALUE_LENGTH"] = 49152] = "VALUE_LENGTH";
        BinTrieFlags2[BinTrieFlags2["BRANCH_LENGTH"] = 16256] = "BRANCH_LENGTH";
        BinTrieFlags2[BinTrieFlags2["JUMP_TABLE"] = 127] = "JUMP_TABLE";
      })(BinTrieFlags = exports.BinTrieFlags || (exports.BinTrieFlags = {}));
      function isNumber(code) {
        return code >= CharCodes.ZERO && code <= CharCodes.NINE;
      }
      function isHexadecimalCharacter(code) {
        return code >= CharCodes.UPPER_A && code <= CharCodes.UPPER_F || code >= CharCodes.LOWER_A && code <= CharCodes.LOWER_F;
      }
      function isAsciiAlphaNumeric(code) {
        return code >= CharCodes.UPPER_A && code <= CharCodes.UPPER_Z || code >= CharCodes.LOWER_A && code <= CharCodes.LOWER_Z || isNumber(code);
      }
      function isEntityInAttributeInvalidEnd(code) {
        return code === CharCodes.EQUALS || isAsciiAlphaNumeric(code);
      }
      var EntityDecoderState;
      (function(EntityDecoderState2) {
        EntityDecoderState2[EntityDecoderState2["EntityStart"] = 0] = "EntityStart";
        EntityDecoderState2[EntityDecoderState2["NumericStart"] = 1] = "NumericStart";
        EntityDecoderState2[EntityDecoderState2["NumericDecimal"] = 2] = "NumericDecimal";
        EntityDecoderState2[EntityDecoderState2["NumericHex"] = 3] = "NumericHex";
        EntityDecoderState2[EntityDecoderState2["NamedEntity"] = 4] = "NamedEntity";
      })(EntityDecoderState || (EntityDecoderState = {}));
      var DecodingMode;
      (function(DecodingMode2) {
        DecodingMode2[DecodingMode2["Legacy"] = 0] = "Legacy";
        DecodingMode2[DecodingMode2["Strict"] = 1] = "Strict";
        DecodingMode2[DecodingMode2["Attribute"] = 2] = "Attribute";
      })(DecodingMode = exports.DecodingMode || (exports.DecodingMode = {}));
      var EntityDecoder = (
        /** @class */
        (function() {
          function EntityDecoder2(decodeTree, emitCodePoint, errors) {
            this.decodeTree = decodeTree;
            this.emitCodePoint = emitCodePoint;
            this.errors = errors;
            this.state = EntityDecoderState.EntityStart;
            this.consumed = 1;
            this.result = 0;
            this.treeIndex = 0;
            this.excess = 1;
            this.decodeMode = DecodingMode.Strict;
          }
          EntityDecoder2.prototype.startEntity = function(decodeMode) {
            this.decodeMode = decodeMode;
            this.state = EntityDecoderState.EntityStart;
            this.result = 0;
            this.treeIndex = 0;
            this.excess = 1;
            this.consumed = 1;
          };
          EntityDecoder2.prototype.write = function(str, offset) {
            switch (this.state) {
              case EntityDecoderState.EntityStart: {
                if (str.charCodeAt(offset) === CharCodes.NUM) {
                  this.state = EntityDecoderState.NumericStart;
                  this.consumed += 1;
                  return this.stateNumericStart(str, offset + 1);
                }
                this.state = EntityDecoderState.NamedEntity;
                return this.stateNamedEntity(str, offset);
              }
              case EntityDecoderState.NumericStart: {
                return this.stateNumericStart(str, offset);
              }
              case EntityDecoderState.NumericDecimal: {
                return this.stateNumericDecimal(str, offset);
              }
              case EntityDecoderState.NumericHex: {
                return this.stateNumericHex(str, offset);
              }
              case EntityDecoderState.NamedEntity: {
                return this.stateNamedEntity(str, offset);
              }
            }
          };
          EntityDecoder2.prototype.stateNumericStart = function(str, offset) {
            if (offset >= str.length) {
              return -1;
            }
            if ((str.charCodeAt(offset) | TO_LOWER_BIT) === CharCodes.LOWER_X) {
              this.state = EntityDecoderState.NumericHex;
              this.consumed += 1;
              return this.stateNumericHex(str, offset + 1);
            }
            this.state = EntityDecoderState.NumericDecimal;
            return this.stateNumericDecimal(str, offset);
          };
          EntityDecoder2.prototype.addToNumericResult = function(str, start, end, base) {
            if (start !== end) {
              var digitCount = end - start;
              this.result = this.result * Math.pow(base, digitCount) + parseInt(str.substr(start, digitCount), base);
              this.consumed += digitCount;
            }
          };
          EntityDecoder2.prototype.stateNumericHex = function(str, offset) {
            var startIdx = offset;
            while (offset < str.length) {
              var char = str.charCodeAt(offset);
              if (isNumber(char) || isHexadecimalCharacter(char)) {
                offset += 1;
              } else {
                this.addToNumericResult(str, startIdx, offset, 16);
                return this.emitNumericEntity(char, 3);
              }
            }
            this.addToNumericResult(str, startIdx, offset, 16);
            return -1;
          };
          EntityDecoder2.prototype.stateNumericDecimal = function(str, offset) {
            var startIdx = offset;
            while (offset < str.length) {
              var char = str.charCodeAt(offset);
              if (isNumber(char)) {
                offset += 1;
              } else {
                this.addToNumericResult(str, startIdx, offset, 10);
                return this.emitNumericEntity(char, 2);
              }
            }
            this.addToNumericResult(str, startIdx, offset, 10);
            return -1;
          };
          EntityDecoder2.prototype.emitNumericEntity = function(lastCp, expectedLength) {
            var _a;
            if (this.consumed <= expectedLength) {
              (_a = this.errors) === null || _a === void 0 ? void 0 : _a.absenceOfDigitsInNumericCharacterReference(this.consumed);
              return 0;
            }
            if (lastCp === CharCodes.SEMI) {
              this.consumed += 1;
            } else if (this.decodeMode === DecodingMode.Strict) {
              return 0;
            }
            this.emitCodePoint((0, decode_codepoint_js_1.replaceCodePoint)(this.result), this.consumed);
            if (this.errors) {
              if (lastCp !== CharCodes.SEMI) {
                this.errors.missingSemicolonAfterCharacterReference();
              }
              this.errors.validateNumericCharacterReference(this.result);
            }
            return this.consumed;
          };
          EntityDecoder2.prototype.stateNamedEntity = function(str, offset) {
            var decodeTree = this.decodeTree;
            var current = decodeTree[this.treeIndex];
            var valueLength = (current & BinTrieFlags.VALUE_LENGTH) >> 14;
            for (; offset < str.length; offset++, this.excess++) {
              var char = str.charCodeAt(offset);
              this.treeIndex = determineBranch(decodeTree, current, this.treeIndex + Math.max(1, valueLength), char);
              if (this.treeIndex < 0) {
                return this.result === 0 || // If we are parsing an attribute
                this.decodeMode === DecodingMode.Attribute && // We shouldn't have consumed any characters after the entity,
                (valueLength === 0 || // And there should be no invalid characters.
                isEntityInAttributeInvalidEnd(char)) ? 0 : this.emitNotTerminatedNamedEntity();
              }
              current = decodeTree[this.treeIndex];
              valueLength = (current & BinTrieFlags.VALUE_LENGTH) >> 14;
              if (valueLength !== 0) {
                if (char === CharCodes.SEMI) {
                  return this.emitNamedEntityData(this.treeIndex, valueLength, this.consumed + this.excess);
                }
                if (this.decodeMode !== DecodingMode.Strict) {
                  this.result = this.treeIndex;
                  this.consumed += this.excess;
                  this.excess = 0;
                }
              }
            }
            return -1;
          };
          EntityDecoder2.prototype.emitNotTerminatedNamedEntity = function() {
            var _a;
            var _b = this, result = _b.result, decodeTree = _b.decodeTree;
            var valueLength = (decodeTree[result] & BinTrieFlags.VALUE_LENGTH) >> 14;
            this.emitNamedEntityData(result, valueLength, this.consumed);
            (_a = this.errors) === null || _a === void 0 ? void 0 : _a.missingSemicolonAfterCharacterReference();
            return this.consumed;
          };
          EntityDecoder2.prototype.emitNamedEntityData = function(result, valueLength, consumed) {
            var decodeTree = this.decodeTree;
            this.emitCodePoint(valueLength === 1 ? decodeTree[result] & ~BinTrieFlags.VALUE_LENGTH : decodeTree[result + 1], consumed);
            if (valueLength === 3) {
              this.emitCodePoint(decodeTree[result + 2], consumed);
            }
            return consumed;
          };
          EntityDecoder2.prototype.end = function() {
            var _a;
            switch (this.state) {
              case EntityDecoderState.NamedEntity: {
                return this.result !== 0 && (this.decodeMode !== DecodingMode.Attribute || this.result === this.treeIndex) ? this.emitNotTerminatedNamedEntity() : 0;
              }
              // Otherwise, emit a numeric entity if we have one.
              case EntityDecoderState.NumericDecimal: {
                return this.emitNumericEntity(0, 2);
              }
              case EntityDecoderState.NumericHex: {
                return this.emitNumericEntity(0, 3);
              }
              case EntityDecoderState.NumericStart: {
                (_a = this.errors) === null || _a === void 0 ? void 0 : _a.absenceOfDigitsInNumericCharacterReference(this.consumed);
                return 0;
              }
              case EntityDecoderState.EntityStart: {
                return 0;
              }
            }
          };
          return EntityDecoder2;
        })()
      );
      exports.EntityDecoder = EntityDecoder;
      function getDecoder(decodeTree) {
        var ret = "";
        var decoder2 = new EntityDecoder(decodeTree, function(str) {
          return ret += (0, decode_codepoint_js_1.fromCodePoint)(str);
        });
        return function decodeWithTrie(str, decodeMode) {
          var lastIndex = 0;
          var offset = 0;
          while ((offset = str.indexOf("&", offset)) >= 0) {
            ret += str.slice(lastIndex, offset);
            decoder2.startEntity(decodeMode);
            var len = decoder2.write(
              str,
              // Skip the "&"
              offset + 1
            );
            if (len < 0) {
              lastIndex = offset + decoder2.end();
              break;
            }
            lastIndex = offset + len;
            offset = len === 0 ? lastIndex + 1 : lastIndex;
          }
          var result = ret + str.slice(lastIndex);
          ret = "";
          return result;
        };
      }
      function determineBranch(decodeTree, current, nodeIdx, char) {
        var branchCount = (current & BinTrieFlags.BRANCH_LENGTH) >> 7;
        var jumpOffset = current & BinTrieFlags.JUMP_TABLE;
        if (branchCount === 0) {
          return jumpOffset !== 0 && char === jumpOffset ? nodeIdx : -1;
        }
        if (jumpOffset) {
          var value = char - jumpOffset;
          return value < 0 || value >= branchCount ? -1 : decodeTree[nodeIdx + value] - 1;
        }
        var lo = nodeIdx;
        var hi = lo + branchCount - 1;
        while (lo <= hi) {
          var mid = lo + hi >>> 1;
          var midVal = decodeTree[mid];
          if (midVal < char) {
            lo = mid + 1;
          } else if (midVal > char) {
            hi = mid - 1;
          } else {
            return decodeTree[mid + branchCount];
          }
        }
        return -1;
      }
      exports.determineBranch = determineBranch;
      var htmlDecoder = getDecoder(decode_data_html_js_1.default);
      var xmlDecoder = getDecoder(decode_data_xml_js_1.default);
      function decodeHTML(str, mode) {
        if (mode === void 0) {
          mode = DecodingMode.Legacy;
        }
        return htmlDecoder(str, mode);
      }
      exports.decodeHTML = decodeHTML;
      function decodeHTMLAttribute(str) {
        return htmlDecoder(str, DecodingMode.Attribute);
      }
      exports.decodeHTMLAttribute = decodeHTMLAttribute;
      function decodeHTMLStrict(str) {
        return htmlDecoder(str, DecodingMode.Strict);
      }
      exports.decodeHTMLStrict = decodeHTMLStrict;
      function decodeXML(str) {
        return xmlDecoder(str, DecodingMode.Strict);
      }
      exports.decodeXML = decodeXML;
    }
  });

  // node_modules/.pnpm/entities@4.5.0/node_modules/entities/lib/generated/encode-html.js
  var require_encode_html = __commonJS({
    "node_modules/.pnpm/entities@4.5.0/node_modules/entities/lib/generated/encode-html.js"(exports) {
      "use strict";
      Object.defineProperty(exports, "__esModule", { value: true });
      function restoreDiff(arr) {
        for (var i = 1; i < arr.length; i++) {
          arr[i][0] += arr[i - 1][0] + 1;
        }
        return arr;
      }
      exports.default = new Map(/* @__PURE__ */ restoreDiff([[9, "&Tab;"], [0, "&NewLine;"], [22, "&excl;"], [0, "&quot;"], [0, "&num;"], [0, "&dollar;"], [0, "&percnt;"], [0, "&amp;"], [0, "&apos;"], [0, "&lpar;"], [0, "&rpar;"], [0, "&ast;"], [0, "&plus;"], [0, "&comma;"], [1, "&period;"], [0, "&sol;"], [10, "&colon;"], [0, "&semi;"], [0, { v: "&lt;", n: 8402, o: "&nvlt;" }], [0, { v: "&equals;", n: 8421, o: "&bne;" }], [0, { v: "&gt;", n: 8402, o: "&nvgt;" }], [0, "&quest;"], [0, "&commat;"], [26, "&lbrack;"], [0, "&bsol;"], [0, "&rbrack;"], [0, "&Hat;"], [0, "&lowbar;"], [0, "&DiacriticalGrave;"], [5, { n: 106, o: "&fjlig;" }], [20, "&lbrace;"], [0, "&verbar;"], [0, "&rbrace;"], [34, "&nbsp;"], [0, "&iexcl;"], [0, "&cent;"], [0, "&pound;"], [0, "&curren;"], [0, "&yen;"], [0, "&brvbar;"], [0, "&sect;"], [0, "&die;"], [0, "&copy;"], [0, "&ordf;"], [0, "&laquo;"], [0, "&not;"], [0, "&shy;"], [0, "&circledR;"], [0, "&macr;"], [0, "&deg;"], [0, "&PlusMinus;"], [0, "&sup2;"], [0, "&sup3;"], [0, "&acute;"], [0, "&micro;"], [0, "&para;"], [0, "&centerdot;"], [0, "&cedil;"], [0, "&sup1;"], [0, "&ordm;"], [0, "&raquo;"], [0, "&frac14;"], [0, "&frac12;"], [0, "&frac34;"], [0, "&iquest;"], [0, "&Agrave;"], [0, "&Aacute;"], [0, "&Acirc;"], [0, "&Atilde;"], [0, "&Auml;"], [0, "&angst;"], [0, "&AElig;"], [0, "&Ccedil;"], [0, "&Egrave;"], [0, "&Eacute;"], [0, "&Ecirc;"], [0, "&Euml;"], [0, "&Igrave;"], [0, "&Iacute;"], [0, "&Icirc;"], [0, "&Iuml;"], [0, "&ETH;"], [0, "&Ntilde;"], [0, "&Ograve;"], [0, "&Oacute;"], [0, "&Ocirc;"], [0, "&Otilde;"], [0, "&Ouml;"], [0, "&times;"], [0, "&Oslash;"], [0, "&Ugrave;"], [0, "&Uacute;"], [0, "&Ucirc;"], [0, "&Uuml;"], [0, "&Yacute;"], [0, "&THORN;"], [0, "&szlig;"], [0, "&agrave;"], [0, "&aacute;"], [0, "&acirc;"], [0, "&atilde;"], [0, "&auml;"], [0, "&aring;"], [0, "&aelig;"], [0, "&ccedil;"], [0, "&egrave;"], [0, "&eacute;"], [0, "&ecirc;"], [0, "&euml;"], [0, "&igrave;"], [0, "&iacute;"], [0, "&icirc;"], [0, "&iuml;"], [0, "&eth;"], [0, "&ntilde;"], [0, "&ograve;"], [0, "&oacute;"], [0, "&ocirc;"], [0, "&otilde;"], [0, "&ouml;"], [0, "&div;"], [0, "&oslash;"], [0, "&ugrave;"], [0, "&uacute;"], [0, "&ucirc;"], [0, "&uuml;"], [0, "&yacute;"], [0, "&thorn;"], [0, "&yuml;"], [0, "&Amacr;"], [0, "&amacr;"], [0, "&Abreve;"], [0, "&abreve;"], [0, "&Aogon;"], [0, "&aogon;"], [0, "&Cacute;"], [0, "&cacute;"], [0, "&Ccirc;"], [0, "&ccirc;"], [0, "&Cdot;"], [0, "&cdot;"], [0, "&Ccaron;"], [0, "&ccaron;"], [0, "&Dcaron;"], [0, "&dcaron;"], [0, "&Dstrok;"], [0, "&dstrok;"], [0, "&Emacr;"], [0, "&emacr;"], [2, "&Edot;"], [0, "&edot;"], [0, "&Eogon;"], [0, "&eogon;"], [0, "&Ecaron;"], [0, "&ecaron;"], [0, "&Gcirc;"], [0, "&gcirc;"], [0, "&Gbreve;"], [0, "&gbreve;"], [0, "&Gdot;"], [0, "&gdot;"], [0, "&Gcedil;"], [1, "&Hcirc;"], [0, "&hcirc;"], [0, "&Hstrok;"], [0, "&hstrok;"], [0, "&Itilde;"], [0, "&itilde;"], [0, "&Imacr;"], [0, "&imacr;"], [2, "&Iogon;"], [0, "&iogon;"], [0, "&Idot;"], [0, "&imath;"], [0, "&IJlig;"], [0, "&ijlig;"], [0, "&Jcirc;"], [0, "&jcirc;"], [0, "&Kcedil;"], [0, "&kcedil;"], [0, "&kgreen;"], [0, "&Lacute;"], [0, "&lacute;"], [0, "&Lcedil;"], [0, "&lcedil;"], [0, "&Lcaron;"], [0, "&lcaron;"], [0, "&Lmidot;"], [0, "&lmidot;"], [0, "&Lstrok;"], [0, "&lstrok;"], [0, "&Nacute;"], [0, "&nacute;"], [0, "&Ncedil;"], [0, "&ncedil;"], [0, "&Ncaron;"], [0, "&ncaron;"], [0, "&napos;"], [0, "&ENG;"], [0, "&eng;"], [0, "&Omacr;"], [0, "&omacr;"], [2, "&Odblac;"], [0, "&odblac;"], [0, "&OElig;"], [0, "&oelig;"], [0, "&Racute;"], [0, "&racute;"], [0, "&Rcedil;"], [0, "&rcedil;"], [0, "&Rcaron;"], [0, "&rcaron;"], [0, "&Sacute;"], [0, "&sacute;"], [0, "&Scirc;"], [0, "&scirc;"], [0, "&Scedil;"], [0, "&scedil;"], [0, "&Scaron;"], [0, "&scaron;"], [0, "&Tcedil;"], [0, "&tcedil;"], [0, "&Tcaron;"], [0, "&tcaron;"], [0, "&Tstrok;"], [0, "&tstrok;"], [0, "&Utilde;"], [0, "&utilde;"], [0, "&Umacr;"], [0, "&umacr;"], [0, "&Ubreve;"], [0, "&ubreve;"], [0, "&Uring;"], [0, "&uring;"], [0, "&Udblac;"], [0, "&udblac;"], [0, "&Uogon;"], [0, "&uogon;"], [0, "&Wcirc;"], [0, "&wcirc;"], [0, "&Ycirc;"], [0, "&ycirc;"], [0, "&Yuml;"], [0, "&Zacute;"], [0, "&zacute;"], [0, "&Zdot;"], [0, "&zdot;"], [0, "&Zcaron;"], [0, "&zcaron;"], [19, "&fnof;"], [34, "&imped;"], [63, "&gacute;"], [65, "&jmath;"], [142, "&circ;"], [0, "&caron;"], [16, "&breve;"], [0, "&DiacriticalDot;"], [0, "&ring;"], [0, "&ogon;"], [0, "&DiacriticalTilde;"], [0, "&dblac;"], [51, "&DownBreve;"], [127, "&Alpha;"], [0, "&Beta;"], [0, "&Gamma;"], [0, "&Delta;"], [0, "&Epsilon;"], [0, "&Zeta;"], [0, "&Eta;"], [0, "&Theta;"], [0, "&Iota;"], [0, "&Kappa;"], [0, "&Lambda;"], [0, "&Mu;"], [0, "&Nu;"], [0, "&Xi;"], [0, "&Omicron;"], [0, "&Pi;"], [0, "&Rho;"], [1, "&Sigma;"], [0, "&Tau;"], [0, "&Upsilon;"], [0, "&Phi;"], [0, "&Chi;"], [0, "&Psi;"], [0, "&ohm;"], [7, "&alpha;"], [0, "&beta;"], [0, "&gamma;"], [0, "&delta;"], [0, "&epsi;"], [0, "&zeta;"], [0, "&eta;"], [0, "&theta;"], [0, "&iota;"], [0, "&kappa;"], [0, "&lambda;"], [0, "&mu;"], [0, "&nu;"], [0, "&xi;"], [0, "&omicron;"], [0, "&pi;"], [0, "&rho;"], [0, "&sigmaf;"], [0, "&sigma;"], [0, "&tau;"], [0, "&upsi;"], [0, "&phi;"], [0, "&chi;"], [0, "&psi;"], [0, "&omega;"], [7, "&thetasym;"], [0, "&Upsi;"], [2, "&phiv;"], [0, "&piv;"], [5, "&Gammad;"], [0, "&digamma;"], [18, "&kappav;"], [0, "&rhov;"], [3, "&epsiv;"], [0, "&backepsilon;"], [10, "&IOcy;"], [0, "&DJcy;"], [0, "&GJcy;"], [0, "&Jukcy;"], [0, "&DScy;"], [0, "&Iukcy;"], [0, "&YIcy;"], [0, "&Jsercy;"], [0, "&LJcy;"], [0, "&NJcy;"], [0, "&TSHcy;"], [0, "&KJcy;"], [1, "&Ubrcy;"], [0, "&DZcy;"], [0, "&Acy;"], [0, "&Bcy;"], [0, "&Vcy;"], [0, "&Gcy;"], [0, "&Dcy;"], [0, "&IEcy;"], [0, "&ZHcy;"], [0, "&Zcy;"], [0, "&Icy;"], [0, "&Jcy;"], [0, "&Kcy;"], [0, "&Lcy;"], [0, "&Mcy;"], [0, "&Ncy;"], [0, "&Ocy;"], [0, "&Pcy;"], [0, "&Rcy;"], [0, "&Scy;"], [0, "&Tcy;"], [0, "&Ucy;"], [0, "&Fcy;"], [0, "&KHcy;"], [0, "&TScy;"], [0, "&CHcy;"], [0, "&SHcy;"], [0, "&SHCHcy;"], [0, "&HARDcy;"], [0, "&Ycy;"], [0, "&SOFTcy;"], [0, "&Ecy;"], [0, "&YUcy;"], [0, "&YAcy;"], [0, "&acy;"], [0, "&bcy;"], [0, "&vcy;"], [0, "&gcy;"], [0, "&dcy;"], [0, "&iecy;"], [0, "&zhcy;"], [0, "&zcy;"], [0, "&icy;"], [0, "&jcy;"], [0, "&kcy;"], [0, "&lcy;"], [0, "&mcy;"], [0, "&ncy;"], [0, "&ocy;"], [0, "&pcy;"], [0, "&rcy;"], [0, "&scy;"], [0, "&tcy;"], [0, "&ucy;"], [0, "&fcy;"], [0, "&khcy;"], [0, "&tscy;"], [0, "&chcy;"], [0, "&shcy;"], [0, "&shchcy;"], [0, "&hardcy;"], [0, "&ycy;"], [0, "&softcy;"], [0, "&ecy;"], [0, "&yucy;"], [0, "&yacy;"], [1, "&iocy;"], [0, "&djcy;"], [0, "&gjcy;"], [0, "&jukcy;"], [0, "&dscy;"], [0, "&iukcy;"], [0, "&yicy;"], [0, "&jsercy;"], [0, "&ljcy;"], [0, "&njcy;"], [0, "&tshcy;"], [0, "&kjcy;"], [1, "&ubrcy;"], [0, "&dzcy;"], [7074, "&ensp;"], [0, "&emsp;"], [0, "&emsp13;"], [0, "&emsp14;"], [1, "&numsp;"], [0, "&puncsp;"], [0, "&ThinSpace;"], [0, "&hairsp;"], [0, "&NegativeMediumSpace;"], [0, "&zwnj;"], [0, "&zwj;"], [0, "&lrm;"], [0, "&rlm;"], [0, "&dash;"], [2, "&ndash;"], [0, "&mdash;"], [0, "&horbar;"], [0, "&Verbar;"], [1, "&lsquo;"], [0, "&CloseCurlyQuote;"], [0, "&lsquor;"], [1, "&ldquo;"], [0, "&CloseCurlyDoubleQuote;"], [0, "&bdquo;"], [1, "&dagger;"], [0, "&Dagger;"], [0, "&bull;"], [2, "&nldr;"], [0, "&hellip;"], [9, "&permil;"], [0, "&pertenk;"], [0, "&prime;"], [0, "&Prime;"], [0, "&tprime;"], [0, "&backprime;"], [3, "&lsaquo;"], [0, "&rsaquo;"], [3, "&oline;"], [2, "&caret;"], [1, "&hybull;"], [0, "&frasl;"], [10, "&bsemi;"], [7, "&qprime;"], [7, { v: "&MediumSpace;", n: 8202, o: "&ThickSpace;" }], [0, "&NoBreak;"], [0, "&af;"], [0, "&InvisibleTimes;"], [0, "&ic;"], [72, "&euro;"], [46, "&tdot;"], [0, "&DotDot;"], [37, "&complexes;"], [2, "&incare;"], [4, "&gscr;"], [0, "&hamilt;"], [0, "&Hfr;"], [0, "&Hopf;"], [0, "&planckh;"], [0, "&hbar;"], [0, "&imagline;"], [0, "&Ifr;"], [0, "&lagran;"], [0, "&ell;"], [1, "&naturals;"], [0, "&numero;"], [0, "&copysr;"], [0, "&weierp;"], [0, "&Popf;"], [0, "&Qopf;"], [0, "&realine;"], [0, "&real;"], [0, "&reals;"], [0, "&rx;"], [3, "&trade;"], [1, "&integers;"], [2, "&mho;"], [0, "&zeetrf;"], [0, "&iiota;"], [2, "&bernou;"], [0, "&Cayleys;"], [1, "&escr;"], [0, "&Escr;"], [0, "&Fouriertrf;"], [1, "&Mellintrf;"], [0, "&order;"], [0, "&alefsym;"], [0, "&beth;"], [0, "&gimel;"], [0, "&daleth;"], [12, "&CapitalDifferentialD;"], [0, "&dd;"], [0, "&ee;"], [0, "&ii;"], [10, "&frac13;"], [0, "&frac23;"], [0, "&frac15;"], [0, "&frac25;"], [0, "&frac35;"], [0, "&frac45;"], [0, "&frac16;"], [0, "&frac56;"], [0, "&frac18;"], [0, "&frac38;"], [0, "&frac58;"], [0, "&frac78;"], [49, "&larr;"], [0, "&ShortUpArrow;"], [0, "&rarr;"], [0, "&darr;"], [0, "&harr;"], [0, "&updownarrow;"], [0, "&nwarr;"], [0, "&nearr;"], [0, "&LowerRightArrow;"], [0, "&LowerLeftArrow;"], [0, "&nlarr;"], [0, "&nrarr;"], [1, { v: "&rarrw;", n: 824, o: "&nrarrw;" }], [0, "&Larr;"], [0, "&Uarr;"], [0, "&Rarr;"], [0, "&Darr;"], [0, "&larrtl;"], [0, "&rarrtl;"], [0, "&LeftTeeArrow;"], [0, "&mapstoup;"], [0, "&map;"], [0, "&DownTeeArrow;"], [1, "&hookleftarrow;"], [0, "&hookrightarrow;"], [0, "&larrlp;"], [0, "&looparrowright;"], [0, "&harrw;"], [0, "&nharr;"], [1, "&lsh;"], [0, "&rsh;"], [0, "&ldsh;"], [0, "&rdsh;"], [1, "&crarr;"], [0, "&cularr;"], [0, "&curarr;"], [2, "&circlearrowleft;"], [0, "&circlearrowright;"], [0, "&leftharpoonup;"], [0, "&DownLeftVector;"], [0, "&RightUpVector;"], [0, "&LeftUpVector;"], [0, "&rharu;"], [0, "&DownRightVector;"], [0, "&dharr;"], [0, "&dharl;"], [0, "&RightArrowLeftArrow;"], [0, "&udarr;"], [0, "&LeftArrowRightArrow;"], [0, "&leftleftarrows;"], [0, "&upuparrows;"], [0, "&rightrightarrows;"], [0, "&ddarr;"], [0, "&leftrightharpoons;"], [0, "&Equilibrium;"], [0, "&nlArr;"], [0, "&nhArr;"], [0, "&nrArr;"], [0, "&DoubleLeftArrow;"], [0, "&DoubleUpArrow;"], [0, "&DoubleRightArrow;"], [0, "&dArr;"], [0, "&DoubleLeftRightArrow;"], [0, "&DoubleUpDownArrow;"], [0, "&nwArr;"], [0, "&neArr;"], [0, "&seArr;"], [0, "&swArr;"], [0, "&lAarr;"], [0, "&rAarr;"], [1, "&zigrarr;"], [6, "&larrb;"], [0, "&rarrb;"], [15, "&DownArrowUpArrow;"], [7, "&loarr;"], [0, "&roarr;"], [0, "&hoarr;"], [0, "&forall;"], [0, "&comp;"], [0, { v: "&part;", n: 824, o: "&npart;" }], [0, "&exist;"], [0, "&nexist;"], [0, "&empty;"], [1, "&Del;"], [0, "&Element;"], [0, "&NotElement;"], [1, "&ni;"], [0, "&notni;"], [2, "&prod;"], [0, "&coprod;"], [0, "&sum;"], [0, "&minus;"], [0, "&MinusPlus;"], [0, "&dotplus;"], [1, "&Backslash;"], [0, "&lowast;"], [0, "&compfn;"], [1, "&radic;"], [2, "&prop;"], [0, "&infin;"], [0, "&angrt;"], [0, { v: "&ang;", n: 8402, o: "&nang;" }], [0, "&angmsd;"], [0, "&angsph;"], [0, "&mid;"], [0, "&nmid;"], [0, "&DoubleVerticalBar;"], [0, "&NotDoubleVerticalBar;"], [0, "&and;"], [0, "&or;"], [0, { v: "&cap;", n: 65024, o: "&caps;" }], [0, { v: "&cup;", n: 65024, o: "&cups;" }], [0, "&int;"], [0, "&Int;"], [0, "&iiint;"], [0, "&conint;"], [0, "&Conint;"], [0, "&Cconint;"], [0, "&cwint;"], [0, "&ClockwiseContourIntegral;"], [0, "&awconint;"], [0, "&there4;"], [0, "&becaus;"], [0, "&ratio;"], [0, "&Colon;"], [0, "&dotminus;"], [1, "&mDDot;"], [0, "&homtht;"], [0, { v: "&sim;", n: 8402, o: "&nvsim;" }], [0, { v: "&backsim;", n: 817, o: "&race;" }], [0, { v: "&ac;", n: 819, o: "&acE;" }], [0, "&acd;"], [0, "&VerticalTilde;"], [0, "&NotTilde;"], [0, { v: "&eqsim;", n: 824, o: "&nesim;" }], [0, "&sime;"], [0, "&NotTildeEqual;"], [0, "&cong;"], [0, "&simne;"], [0, "&ncong;"], [0, "&ap;"], [0, "&nap;"], [0, "&ape;"], [0, { v: "&apid;", n: 824, o: "&napid;" }], [0, "&backcong;"], [0, { v: "&asympeq;", n: 8402, o: "&nvap;" }], [0, { v: "&bump;", n: 824, o: "&nbump;" }], [0, { v: "&bumpe;", n: 824, o: "&nbumpe;" }], [0, { v: "&doteq;", n: 824, o: "&nedot;" }], [0, "&doteqdot;"], [0, "&efDot;"], [0, "&erDot;"], [0, "&Assign;"], [0, "&ecolon;"], [0, "&ecir;"], [0, "&circeq;"], [1, "&wedgeq;"], [0, "&veeeq;"], [1, "&triangleq;"], [2, "&equest;"], [0, "&ne;"], [0, { v: "&Congruent;", n: 8421, o: "&bnequiv;" }], [0, "&nequiv;"], [1, { v: "&le;", n: 8402, o: "&nvle;" }], [0, { v: "&ge;", n: 8402, o: "&nvge;" }], [0, { v: "&lE;", n: 824, o: "&nlE;" }], [0, { v: "&gE;", n: 824, o: "&ngE;" }], [0, { v: "&lnE;", n: 65024, o: "&lvertneqq;" }], [0, { v: "&gnE;", n: 65024, o: "&gvertneqq;" }], [0, { v: "&ll;", n: new Map(/* @__PURE__ */ restoreDiff([[824, "&nLtv;"], [7577, "&nLt;"]])) }], [0, { v: "&gg;", n: new Map(/* @__PURE__ */ restoreDiff([[824, "&nGtv;"], [7577, "&nGt;"]])) }], [0, "&between;"], [0, "&NotCupCap;"], [0, "&nless;"], [0, "&ngt;"], [0, "&nle;"], [0, "&nge;"], [0, "&lesssim;"], [0, "&GreaterTilde;"], [0, "&nlsim;"], [0, "&ngsim;"], [0, "&LessGreater;"], [0, "&gl;"], [0, "&NotLessGreater;"], [0, "&NotGreaterLess;"], [0, "&pr;"], [0, "&sc;"], [0, "&prcue;"], [0, "&sccue;"], [0, "&PrecedesTilde;"], [0, { v: "&scsim;", n: 824, o: "&NotSucceedsTilde;" }], [0, "&NotPrecedes;"], [0, "&NotSucceeds;"], [0, { v: "&sub;", n: 8402, o: "&NotSubset;" }], [0, { v: "&sup;", n: 8402, o: "&NotSuperset;" }], [0, "&nsub;"], [0, "&nsup;"], [0, "&sube;"], [0, "&supe;"], [0, "&NotSubsetEqual;"], [0, "&NotSupersetEqual;"], [0, { v: "&subne;", n: 65024, o: "&varsubsetneq;" }], [0, { v: "&supne;", n: 65024, o: "&varsupsetneq;" }], [1, "&cupdot;"], [0, "&UnionPlus;"], [0, { v: "&sqsub;", n: 824, o: "&NotSquareSubset;" }], [0, { v: "&sqsup;", n: 824, o: "&NotSquareSuperset;" }], [0, "&sqsube;"], [0, "&sqsupe;"], [0, { v: "&sqcap;", n: 65024, o: "&sqcaps;" }], [0, { v: "&sqcup;", n: 65024, o: "&sqcups;" }], [0, "&CirclePlus;"], [0, "&CircleMinus;"], [0, "&CircleTimes;"], [0, "&osol;"], [0, "&CircleDot;"], [0, "&circledcirc;"], [0, "&circledast;"], [1, "&circleddash;"], [0, "&boxplus;"], [0, "&boxminus;"], [0, "&boxtimes;"], [0, "&dotsquare;"], [0, "&RightTee;"], [0, "&dashv;"], [0, "&DownTee;"], [0, "&bot;"], [1, "&models;"], [0, "&DoubleRightTee;"], [0, "&Vdash;"], [0, "&Vvdash;"], [0, "&VDash;"], [0, "&nvdash;"], [0, "&nvDash;"], [0, "&nVdash;"], [0, "&nVDash;"], [0, "&prurel;"], [1, "&LeftTriangle;"], [0, "&RightTriangle;"], [0, { v: "&LeftTriangleEqual;", n: 8402, o: "&nvltrie;" }], [0, { v: "&RightTriangleEqual;", n: 8402, o: "&nvrtrie;" }], [0, "&origof;"], [0, "&imof;"], [0, "&multimap;"], [0, "&hercon;"], [0, "&intcal;"], [0, "&veebar;"], [1, "&barvee;"], [0, "&angrtvb;"], [0, "&lrtri;"], [0, "&bigwedge;"], [0, "&bigvee;"], [0, "&bigcap;"], [0, "&bigcup;"], [0, "&diam;"], [0, "&sdot;"], [0, "&sstarf;"], [0, "&divideontimes;"], [0, "&bowtie;"], [0, "&ltimes;"], [0, "&rtimes;"], [0, "&leftthreetimes;"], [0, "&rightthreetimes;"], [0, "&backsimeq;"], [0, "&curlyvee;"], [0, "&curlywedge;"], [0, "&Sub;"], [0, "&Sup;"], [0, "&Cap;"], [0, "&Cup;"], [0, "&fork;"], [0, "&epar;"], [0, "&lessdot;"], [0, "&gtdot;"], [0, { v: "&Ll;", n: 824, o: "&nLl;" }], [0, { v: "&Gg;", n: 824, o: "&nGg;" }], [0, { v: "&leg;", n: 65024, o: "&lesg;" }], [0, { v: "&gel;", n: 65024, o: "&gesl;" }], [2, "&cuepr;"], [0, "&cuesc;"], [0, "&NotPrecedesSlantEqual;"], [0, "&NotSucceedsSlantEqual;"], [0, "&NotSquareSubsetEqual;"], [0, "&NotSquareSupersetEqual;"], [2, "&lnsim;"], [0, "&gnsim;"], [0, "&precnsim;"], [0, "&scnsim;"], [0, "&nltri;"], [0, "&NotRightTriangle;"], [0, "&nltrie;"], [0, "&NotRightTriangleEqual;"], [0, "&vellip;"], [0, "&ctdot;"], [0, "&utdot;"], [0, "&dtdot;"], [0, "&disin;"], [0, "&isinsv;"], [0, "&isins;"], [0, { v: "&isindot;", n: 824, o: "&notindot;" }], [0, "&notinvc;"], [0, "&notinvb;"], [1, { v: "&isinE;", n: 824, o: "&notinE;" }], [0, "&nisd;"], [0, "&xnis;"], [0, "&nis;"], [0, "&notnivc;"], [0, "&notnivb;"], [6, "&barwed;"], [0, "&Barwed;"], [1, "&lceil;"], [0, "&rceil;"], [0, "&LeftFloor;"], [0, "&rfloor;"], [0, "&drcrop;"], [0, "&dlcrop;"], [0, "&urcrop;"], [0, "&ulcrop;"], [0, "&bnot;"], [1, "&profline;"], [0, "&profsurf;"], [1, "&telrec;"], [0, "&target;"], [5, "&ulcorn;"], [0, "&urcorn;"], [0, "&dlcorn;"], [0, "&drcorn;"], [2, "&frown;"], [0, "&smile;"], [9, "&cylcty;"], [0, "&profalar;"], [7, "&topbot;"], [6, "&ovbar;"], [1, "&solbar;"], [60, "&angzarr;"], [51, "&lmoustache;"], [0, "&rmoustache;"], [2, "&OverBracket;"], [0, "&bbrk;"], [0, "&bbrktbrk;"], [37, "&OverParenthesis;"], [0, "&UnderParenthesis;"], [0, "&OverBrace;"], [0, "&UnderBrace;"], [2, "&trpezium;"], [4, "&elinters;"], [59, "&blank;"], [164, "&circledS;"], [55, "&boxh;"], [1, "&boxv;"], [9, "&boxdr;"], [3, "&boxdl;"], [3, "&boxur;"], [3, "&boxul;"], [3, "&boxvr;"], [7, "&boxvl;"], [7, "&boxhd;"], [7, "&boxhu;"], [7, "&boxvh;"], [19, "&boxH;"], [0, "&boxV;"], [0, "&boxdR;"], [0, "&boxDr;"], [0, "&boxDR;"], [0, "&boxdL;"], [0, "&boxDl;"], [0, "&boxDL;"], [0, "&boxuR;"], [0, "&boxUr;"], [0, "&boxUR;"], [0, "&boxuL;"], [0, "&boxUl;"], [0, "&boxUL;"], [0, "&boxvR;"], [0, "&boxVr;"], [0, "&boxVR;"], [0, "&boxvL;"], [0, "&boxVl;"], [0, "&boxVL;"], [0, "&boxHd;"], [0, "&boxhD;"], [0, "&boxHD;"], [0, "&boxHu;"], [0, "&boxhU;"], [0, "&boxHU;"], [0, "&boxvH;"], [0, "&boxVh;"], [0, "&boxVH;"], [19, "&uhblk;"], [3, "&lhblk;"], [3, "&block;"], [8, "&blk14;"], [0, "&blk12;"], [0, "&blk34;"], [13, "&square;"], [8, "&blacksquare;"], [0, "&EmptyVerySmallSquare;"], [1, "&rect;"], [0, "&marker;"], [2, "&fltns;"], [1, "&bigtriangleup;"], [0, "&blacktriangle;"], [0, "&triangle;"], [2, "&blacktriangleright;"], [0, "&rtri;"], [3, "&bigtriangledown;"], [0, "&blacktriangledown;"], [0, "&dtri;"], [2, "&blacktriangleleft;"], [0, "&ltri;"], [6, "&loz;"], [0, "&cir;"], [32, "&tridot;"], [2, "&bigcirc;"], [8, "&ultri;"], [0, "&urtri;"], [0, "&lltri;"], [0, "&EmptySmallSquare;"], [0, "&FilledSmallSquare;"], [8, "&bigstar;"], [0, "&star;"], [7, "&phone;"], [49, "&female;"], [1, "&male;"], [29, "&spades;"], [2, "&clubs;"], [1, "&hearts;"], [0, "&diamondsuit;"], [3, "&sung;"], [2, "&flat;"], [0, "&natural;"], [0, "&sharp;"], [163, "&check;"], [3, "&cross;"], [8, "&malt;"], [21, "&sext;"], [33, "&VerticalSeparator;"], [25, "&lbbrk;"], [0, "&rbbrk;"], [84, "&bsolhsub;"], [0, "&suphsol;"], [28, "&LeftDoubleBracket;"], [0, "&RightDoubleBracket;"], [0, "&lang;"], [0, "&rang;"], [0, "&Lang;"], [0, "&Rang;"], [0, "&loang;"], [0, "&roang;"], [7, "&longleftarrow;"], [0, "&longrightarrow;"], [0, "&longleftrightarrow;"], [0, "&DoubleLongLeftArrow;"], [0, "&DoubleLongRightArrow;"], [0, "&DoubleLongLeftRightArrow;"], [1, "&longmapsto;"], [2, "&dzigrarr;"], [258, "&nvlArr;"], [0, "&nvrArr;"], [0, "&nvHarr;"], [0, "&Map;"], [6, "&lbarr;"], [0, "&bkarow;"], [0, "&lBarr;"], [0, "&dbkarow;"], [0, "&drbkarow;"], [0, "&DDotrahd;"], [0, "&UpArrowBar;"], [0, "&DownArrowBar;"], [2, "&Rarrtl;"], [2, "&latail;"], [0, "&ratail;"], [0, "&lAtail;"], [0, "&rAtail;"], [0, "&larrfs;"], [0, "&rarrfs;"], [0, "&larrbfs;"], [0, "&rarrbfs;"], [2, "&nwarhk;"], [0, "&nearhk;"], [0, "&hksearow;"], [0, "&hkswarow;"], [0, "&nwnear;"], [0, "&nesear;"], [0, "&seswar;"], [0, "&swnwar;"], [8, { v: "&rarrc;", n: 824, o: "&nrarrc;" }], [1, "&cudarrr;"], [0, "&ldca;"], [0, "&rdca;"], [0, "&cudarrl;"], [0, "&larrpl;"], [2, "&curarrm;"], [0, "&cularrp;"], [7, "&rarrpl;"], [2, "&harrcir;"], [0, "&Uarrocir;"], [0, "&lurdshar;"], [0, "&ldrushar;"], [2, "&LeftRightVector;"], [0, "&RightUpDownVector;"], [0, "&DownLeftRightVector;"], [0, "&LeftUpDownVector;"], [0, "&LeftVectorBar;"], [0, "&RightVectorBar;"], [0, "&RightUpVectorBar;"], [0, "&RightDownVectorBar;"], [0, "&DownLeftVectorBar;"], [0, "&DownRightVectorBar;"], [0, "&LeftUpVectorBar;"], [0, "&LeftDownVectorBar;"], [0, "&LeftTeeVector;"], [0, "&RightTeeVector;"], [0, "&RightUpTeeVector;"], [0, "&RightDownTeeVector;"], [0, "&DownLeftTeeVector;"], [0, "&DownRightTeeVector;"], [0, "&LeftUpTeeVector;"], [0, "&LeftDownTeeVector;"], [0, "&lHar;"], [0, "&uHar;"], [0, "&rHar;"], [0, "&dHar;"], [0, "&luruhar;"], [0, "&ldrdhar;"], [0, "&ruluhar;"], [0, "&rdldhar;"], [0, "&lharul;"], [0, "&llhard;"], [0, "&rharul;"], [0, "&lrhard;"], [0, "&udhar;"], [0, "&duhar;"], [0, "&RoundImplies;"], [0, "&erarr;"], [0, "&simrarr;"], [0, "&larrsim;"], [0, "&rarrsim;"], [0, "&rarrap;"], [0, "&ltlarr;"], [1, "&gtrarr;"], [0, "&subrarr;"], [1, "&suplarr;"], [0, "&lfisht;"], [0, "&rfisht;"], [0, "&ufisht;"], [0, "&dfisht;"], [5, "&lopar;"], [0, "&ropar;"], [4, "&lbrke;"], [0, "&rbrke;"], [0, "&lbrkslu;"], [0, "&rbrksld;"], [0, "&lbrksld;"], [0, "&rbrkslu;"], [0, "&langd;"], [0, "&rangd;"], [0, "&lparlt;"], [0, "&rpargt;"], [0, "&gtlPar;"], [0, "&ltrPar;"], [3, "&vzigzag;"], [1, "&vangrt;"], [0, "&angrtvbd;"], [6, "&ange;"], [0, "&range;"], [0, "&dwangle;"], [0, "&uwangle;"], [0, "&angmsdaa;"], [0, "&angmsdab;"], [0, "&angmsdac;"], [0, "&angmsdad;"], [0, "&angmsdae;"], [0, "&angmsdaf;"], [0, "&angmsdag;"], [0, "&angmsdah;"], [0, "&bemptyv;"], [0, "&demptyv;"], [0, "&cemptyv;"], [0, "&raemptyv;"], [0, "&laemptyv;"], [0, "&ohbar;"], [0, "&omid;"], [0, "&opar;"], [1, "&operp;"], [1, "&olcross;"], [0, "&odsold;"], [1, "&olcir;"], [0, "&ofcir;"], [0, "&olt;"], [0, "&ogt;"], [0, "&cirscir;"], [0, "&cirE;"], [0, "&solb;"], [0, "&bsolb;"], [3, "&boxbox;"], [3, "&trisb;"], [0, "&rtriltri;"], [0, { v: "&LeftTriangleBar;", n: 824, o: "&NotLeftTriangleBar;" }], [0, { v: "&RightTriangleBar;", n: 824, o: "&NotRightTriangleBar;" }], [11, "&iinfin;"], [0, "&infintie;"], [0, "&nvinfin;"], [4, "&eparsl;"], [0, "&smeparsl;"], [0, "&eqvparsl;"], [5, "&blacklozenge;"], [8, "&RuleDelayed;"], [1, "&dsol;"], [9, "&bigodot;"], [0, "&bigoplus;"], [0, "&bigotimes;"], [1, "&biguplus;"], [1, "&bigsqcup;"], [5, "&iiiint;"], [0, "&fpartint;"], [2, "&cirfnint;"], [0, "&awint;"], [0, "&rppolint;"], [0, "&scpolint;"], [0, "&npolint;"], [0, "&pointint;"], [0, "&quatint;"], [0, "&intlarhk;"], [10, "&pluscir;"], [0, "&plusacir;"], [0, "&simplus;"], [0, "&plusdu;"], [0, "&plussim;"], [0, "&plustwo;"], [1, "&mcomma;"], [0, "&minusdu;"], [2, "&loplus;"], [0, "&roplus;"], [0, "&Cross;"], [0, "&timesd;"], [0, "&timesbar;"], [1, "&smashp;"], [0, "&lotimes;"], [0, "&rotimes;"], [0, "&otimesas;"], [0, "&Otimes;"], [0, "&odiv;"], [0, "&triplus;"], [0, "&triminus;"], [0, "&tritime;"], [0, "&intprod;"], [2, "&amalg;"], [0, "&capdot;"], [1, "&ncup;"], [0, "&ncap;"], [0, "&capand;"], [0, "&cupor;"], [0, "&cupcap;"], [0, "&capcup;"], [0, "&cupbrcap;"], [0, "&capbrcup;"], [0, "&cupcup;"], [0, "&capcap;"], [0, "&ccups;"], [0, "&ccaps;"], [2, "&ccupssm;"], [2, "&And;"], [0, "&Or;"], [0, "&andand;"], [0, "&oror;"], [0, "&orslope;"], [0, "&andslope;"], [1, "&andv;"], [0, "&orv;"], [0, "&andd;"], [0, "&ord;"], [1, "&wedbar;"], [6, "&sdote;"], [3, "&simdot;"], [2, { v: "&congdot;", n: 824, o: "&ncongdot;" }], [0, "&easter;"], [0, "&apacir;"], [0, { v: "&apE;", n: 824, o: "&napE;" }], [0, "&eplus;"], [0, "&pluse;"], [0, "&Esim;"], [0, "&Colone;"], [0, "&Equal;"], [1, "&ddotseq;"], [0, "&equivDD;"], [0, "&ltcir;"], [0, "&gtcir;"], [0, "&ltquest;"], [0, "&gtquest;"], [0, { v: "&leqslant;", n: 824, o: "&nleqslant;" }], [0, { v: "&geqslant;", n: 824, o: "&ngeqslant;" }], [0, "&lesdot;"], [0, "&gesdot;"], [0, "&lesdoto;"], [0, "&gesdoto;"], [0, "&lesdotor;"], [0, "&gesdotol;"], [0, "&lap;"], [0, "&gap;"], [0, "&lne;"], [0, "&gne;"], [0, "&lnap;"], [0, "&gnap;"], [0, "&lEg;"], [0, "&gEl;"], [0, "&lsime;"], [0, "&gsime;"], [0, "&lsimg;"], [0, "&gsiml;"], [0, "&lgE;"], [0, "&glE;"], [0, "&lesges;"], [0, "&gesles;"], [0, "&els;"], [0, "&egs;"], [0, "&elsdot;"], [0, "&egsdot;"], [0, "&el;"], [0, "&eg;"], [2, "&siml;"], [0, "&simg;"], [0, "&simlE;"], [0, "&simgE;"], [0, { v: "&LessLess;", n: 824, o: "&NotNestedLessLess;" }], [0, { v: "&GreaterGreater;", n: 824, o: "&NotNestedGreaterGreater;" }], [1, "&glj;"], [0, "&gla;"], [0, "&ltcc;"], [0, "&gtcc;"], [0, "&lescc;"], [0, "&gescc;"], [0, "&smt;"], [0, "&lat;"], [0, { v: "&smte;", n: 65024, o: "&smtes;" }], [0, { v: "&late;", n: 65024, o: "&lates;" }], [0, "&bumpE;"], [0, { v: "&PrecedesEqual;", n: 824, o: "&NotPrecedesEqual;" }], [0, { v: "&sce;", n: 824, o: "&NotSucceedsEqual;" }], [2, "&prE;"], [0, "&scE;"], [0, "&precneqq;"], [0, "&scnE;"], [0, "&prap;"], [0, "&scap;"], [0, "&precnapprox;"], [0, "&scnap;"], [0, "&Pr;"], [0, "&Sc;"], [0, "&subdot;"], [0, "&supdot;"], [0, "&subplus;"], [0, "&supplus;"], [0, "&submult;"], [0, "&supmult;"], [0, "&subedot;"], [0, "&supedot;"], [0, { v: "&subE;", n: 824, o: "&nsubE;" }], [0, { v: "&supE;", n: 824, o: "&nsupE;" }], [0, "&subsim;"], [0, "&supsim;"], [2, { v: "&subnE;", n: 65024, o: "&varsubsetneqq;" }], [0, { v: "&supnE;", n: 65024, o: "&varsupsetneqq;" }], [2, "&csub;"], [0, "&csup;"], [0, "&csube;"], [0, "&csupe;"], [0, "&subsup;"], [0, "&supsub;"], [0, "&subsub;"], [0, "&supsup;"], [0, "&suphsub;"], [0, "&supdsub;"], [0, "&forkv;"], [0, "&topfork;"], [0, "&mlcp;"], [8, "&Dashv;"], [1, "&Vdashl;"], [0, "&Barv;"], [0, "&vBar;"], [0, "&vBarv;"], [1, "&Vbar;"], [0, "&Not;"], [0, "&bNot;"], [0, "&rnmid;"], [0, "&cirmid;"], [0, "&midcir;"], [0, "&topcir;"], [0, "&nhpar;"], [0, "&parsim;"], [9, { v: "&parsl;", n: 8421, o: "&nparsl;" }], [44343, { n: new Map(/* @__PURE__ */ restoreDiff([[56476, "&Ascr;"], [1, "&Cscr;"], [0, "&Dscr;"], [2, "&Gscr;"], [2, "&Jscr;"], [0, "&Kscr;"], [2, "&Nscr;"], [0, "&Oscr;"], [0, "&Pscr;"], [0, "&Qscr;"], [1, "&Sscr;"], [0, "&Tscr;"], [0, "&Uscr;"], [0, "&Vscr;"], [0, "&Wscr;"], [0, "&Xscr;"], [0, "&Yscr;"], [0, "&Zscr;"], [0, "&ascr;"], [0, "&bscr;"], [0, "&cscr;"], [0, "&dscr;"], [1, "&fscr;"], [1, "&hscr;"], [0, "&iscr;"], [0, "&jscr;"], [0, "&kscr;"], [0, "&lscr;"], [0, "&mscr;"], [0, "&nscr;"], [1, "&pscr;"], [0, "&qscr;"], [0, "&rscr;"], [0, "&sscr;"], [0, "&tscr;"], [0, "&uscr;"], [0, "&vscr;"], [0, "&wscr;"], [0, "&xscr;"], [0, "&yscr;"], [0, "&zscr;"], [52, "&Afr;"], [0, "&Bfr;"], [1, "&Dfr;"], [0, "&Efr;"], [0, "&Ffr;"], [0, "&Gfr;"], [2, "&Jfr;"], [0, "&Kfr;"], [0, "&Lfr;"], [0, "&Mfr;"], [0, "&Nfr;"], [0, "&Ofr;"], [0, "&Pfr;"], [0, "&Qfr;"], [1, "&Sfr;"], [0, "&Tfr;"], [0, "&Ufr;"], [0, "&Vfr;"], [0, "&Wfr;"], [0, "&Xfr;"], [0, "&Yfr;"], [1, "&afr;"], [0, "&bfr;"], [0, "&cfr;"], [0, "&dfr;"], [0, "&efr;"], [0, "&ffr;"], [0, "&gfr;"], [0, "&hfr;"], [0, "&ifr;"], [0, "&jfr;"], [0, "&kfr;"], [0, "&lfr;"], [0, "&mfr;"], [0, "&nfr;"], [0, "&ofr;"], [0, "&pfr;"], [0, "&qfr;"], [0, "&rfr;"], [0, "&sfr;"], [0, "&tfr;"], [0, "&ufr;"], [0, "&vfr;"], [0, "&wfr;"], [0, "&xfr;"], [0, "&yfr;"], [0, "&zfr;"], [0, "&Aopf;"], [0, "&Bopf;"], [1, "&Dopf;"], [0, "&Eopf;"], [0, "&Fopf;"], [0, "&Gopf;"], [1, "&Iopf;"], [0, "&Jopf;"], [0, "&Kopf;"], [0, "&Lopf;"], [0, "&Mopf;"], [1, "&Oopf;"], [3, "&Sopf;"], [0, "&Topf;"], [0, "&Uopf;"], [0, "&Vopf;"], [0, "&Wopf;"], [0, "&Xopf;"], [0, "&Yopf;"], [1, "&aopf;"], [0, "&bopf;"], [0, "&copf;"], [0, "&dopf;"], [0, "&eopf;"], [0, "&fopf;"], [0, "&gopf;"], [0, "&hopf;"], [0, "&iopf;"], [0, "&jopf;"], [0, "&kopf;"], [0, "&lopf;"], [0, "&mopf;"], [0, "&nopf;"], [0, "&oopf;"], [0, "&popf;"], [0, "&qopf;"], [0, "&ropf;"], [0, "&sopf;"], [0, "&topf;"], [0, "&uopf;"], [0, "&vopf;"], [0, "&wopf;"], [0, "&xopf;"], [0, "&yopf;"], [0, "&zopf;"]])) }], [8906, "&fflig;"], [0, "&filig;"], [0, "&fllig;"], [0, "&ffilig;"], [0, "&ffllig;"]]));
    }
  });

  // node_modules/.pnpm/entities@4.5.0/node_modules/entities/lib/escape.js
  var require_escape = __commonJS({
    "node_modules/.pnpm/entities@4.5.0/node_modules/entities/lib/escape.js"(exports) {
      "use strict";
      Object.defineProperty(exports, "__esModule", { value: true });
      exports.escapeText = exports.escapeAttribute = exports.escapeUTF8 = exports.escape = exports.encodeXML = exports.getCodePoint = exports.xmlReplacer = void 0;
      exports.xmlReplacer = /["&'<>$\x80-\uFFFF]/g;
      var xmlCodeMap = /* @__PURE__ */ new Map([
        [34, "&quot;"],
        [38, "&amp;"],
        [39, "&apos;"],
        [60, "&lt;"],
        [62, "&gt;"]
      ]);
      exports.getCodePoint = // eslint-disable-next-line @typescript-eslint/no-unnecessary-condition
      String.prototype.codePointAt != null ? function(str, index) {
        return str.codePointAt(index);
      } : (
        // http://mathiasbynens.be/notes/javascript-encoding#surrogate-formulae
        function(c, index) {
          return (c.charCodeAt(index) & 64512) === 55296 ? (c.charCodeAt(index) - 55296) * 1024 + c.charCodeAt(index + 1) - 56320 + 65536 : c.charCodeAt(index);
        }
      );
      function encodeXML(str) {
        var ret = "";
        var lastIdx = 0;
        var match;
        while ((match = exports.xmlReplacer.exec(str)) !== null) {
          var i = match.index;
          var char = str.charCodeAt(i);
          var next = xmlCodeMap.get(char);
          if (next !== void 0) {
            ret += str.substring(lastIdx, i) + next;
            lastIdx = i + 1;
          } else {
            ret += "".concat(str.substring(lastIdx, i), "&#x").concat((0, exports.getCodePoint)(str, i).toString(16), ";");
            lastIdx = exports.xmlReplacer.lastIndex += Number((char & 64512) === 55296);
          }
        }
        return ret + str.substr(lastIdx);
      }
      exports.encodeXML = encodeXML;
      exports.escape = encodeXML;
      function getEscaper(regex, map) {
        return function escape(data) {
          var match;
          var lastIdx = 0;
          var result = "";
          while (match = regex.exec(data)) {
            if (lastIdx !== match.index) {
              result += data.substring(lastIdx, match.index);
            }
            result += map.get(match[0].charCodeAt(0));
            lastIdx = match.index + 1;
          }
          return result + data.substring(lastIdx);
        };
      }
      exports.escapeUTF8 = getEscaper(/[&<>'"]/g, xmlCodeMap);
      exports.escapeAttribute = getEscaper(/["&\u00A0]/g, /* @__PURE__ */ new Map([
        [34, "&quot;"],
        [38, "&amp;"],
        [160, "&nbsp;"]
      ]));
      exports.escapeText = getEscaper(/[&<>\u00A0]/g, /* @__PURE__ */ new Map([
        [38, "&amp;"],
        [60, "&lt;"],
        [62, "&gt;"],
        [160, "&nbsp;"]
      ]));
    }
  });

  // node_modules/.pnpm/entities@4.5.0/node_modules/entities/lib/encode.js
  var require_encode = __commonJS({
    "node_modules/.pnpm/entities@4.5.0/node_modules/entities/lib/encode.js"(exports) {
      "use strict";
      var __importDefault = exports && exports.__importDefault || function(mod) {
        return mod && mod.__esModule ? mod : { "default": mod };
      };
      Object.defineProperty(exports, "__esModule", { value: true });
      exports.encodeNonAsciiHTML = exports.encodeHTML = void 0;
      var encode_html_js_1 = __importDefault(require_encode_html());
      var escape_js_1 = require_escape();
      var htmlReplacer = /[\t\n!-,./:-@[-`\f{-}$\x80-\uFFFF]/g;
      function encodeHTML(data) {
        return encodeHTMLTrieRe(htmlReplacer, data);
      }
      exports.encodeHTML = encodeHTML;
      function encodeNonAsciiHTML(data) {
        return encodeHTMLTrieRe(escape_js_1.xmlReplacer, data);
      }
      exports.encodeNonAsciiHTML = encodeNonAsciiHTML;
      function encodeHTMLTrieRe(regExp, str) {
        var ret = "";
        var lastIdx = 0;
        var match;
        while ((match = regExp.exec(str)) !== null) {
          var i = match.index;
          ret += str.substring(lastIdx, i);
          var char = str.charCodeAt(i);
          var next = encode_html_js_1.default.get(char);
          if (typeof next === "object") {
            if (i + 1 < str.length) {
              var nextChar = str.charCodeAt(i + 1);
              var value = typeof next.n === "number" ? next.n === nextChar ? next.o : void 0 : next.n.get(nextChar);
              if (value !== void 0) {
                ret += value;
                lastIdx = regExp.lastIndex += 1;
                continue;
              }
            }
            next = next.v;
          }
          if (next !== void 0) {
            ret += next;
            lastIdx = i + 1;
          } else {
            var cp = (0, escape_js_1.getCodePoint)(str, i);
            ret += "&#x".concat(cp.toString(16), ";");
            lastIdx = regExp.lastIndex += Number(cp !== char);
          }
        }
        return ret + str.substr(lastIdx);
      }
    }
  });

  // node_modules/.pnpm/entities@4.5.0/node_modules/entities/lib/index.js
  var require_lib3 = __commonJS({
    "node_modules/.pnpm/entities@4.5.0/node_modules/entities/lib/index.js"(exports) {
      "use strict";
      Object.defineProperty(exports, "__esModule", { value: true });
      exports.decodeXMLStrict = exports.decodeHTML5Strict = exports.decodeHTML4Strict = exports.decodeHTML5 = exports.decodeHTML4 = exports.decodeHTMLAttribute = exports.decodeHTMLStrict = exports.decodeHTML = exports.decodeXML = exports.DecodingMode = exports.EntityDecoder = exports.encodeHTML5 = exports.encodeHTML4 = exports.encodeNonAsciiHTML = exports.encodeHTML = exports.escapeText = exports.escapeAttribute = exports.escapeUTF8 = exports.escape = exports.encodeXML = exports.encode = exports.decodeStrict = exports.decode = exports.EncodingMode = exports.EntityLevel = void 0;
      var decode_js_1 = require_decode();
      var encode_js_1 = require_encode();
      var escape_js_1 = require_escape();
      var EntityLevel;
      (function(EntityLevel2) {
        EntityLevel2[EntityLevel2["XML"] = 0] = "XML";
        EntityLevel2[EntityLevel2["HTML"] = 1] = "HTML";
      })(EntityLevel = exports.EntityLevel || (exports.EntityLevel = {}));
      var EncodingMode;
      (function(EncodingMode2) {
        EncodingMode2[EncodingMode2["UTF8"] = 0] = "UTF8";
        EncodingMode2[EncodingMode2["ASCII"] = 1] = "ASCII";
        EncodingMode2[EncodingMode2["Extensive"] = 2] = "Extensive";
        EncodingMode2[EncodingMode2["Attribute"] = 3] = "Attribute";
        EncodingMode2[EncodingMode2["Text"] = 4] = "Text";
      })(EncodingMode = exports.EncodingMode || (exports.EncodingMode = {}));
      function decode(data, options) {
        if (options === void 0) {
          options = EntityLevel.XML;
        }
        var level = typeof options === "number" ? options : options.level;
        if (level === EntityLevel.HTML) {
          var mode = typeof options === "object" ? options.mode : void 0;
          return (0, decode_js_1.decodeHTML)(data, mode);
        }
        return (0, decode_js_1.decodeXML)(data);
      }
      exports.decode = decode;
      function decodeStrict(data, options) {
        var _a;
        if (options === void 0) {
          options = EntityLevel.XML;
        }
        var opts = typeof options === "number" ? { level: options } : options;
        (_a = opts.mode) !== null && _a !== void 0 ? _a : opts.mode = decode_js_1.DecodingMode.Strict;
        return decode(data, opts);
      }
      exports.decodeStrict = decodeStrict;
      function encode(data, options) {
        if (options === void 0) {
          options = EntityLevel.XML;
        }
        var opts = typeof options === "number" ? { level: options } : options;
        if (opts.mode === EncodingMode.UTF8)
          return (0, escape_js_1.escapeUTF8)(data);
        if (opts.mode === EncodingMode.Attribute)
          return (0, escape_js_1.escapeAttribute)(data);
        if (opts.mode === EncodingMode.Text)
          return (0, escape_js_1.escapeText)(data);
        if (opts.level === EntityLevel.HTML) {
          if (opts.mode === EncodingMode.ASCII) {
            return (0, encode_js_1.encodeNonAsciiHTML)(data);
          }
          return (0, encode_js_1.encodeHTML)(data);
        }
        return (0, escape_js_1.encodeXML)(data);
      }
      exports.encode = encode;
      var escape_js_2 = require_escape();
      Object.defineProperty(exports, "encodeXML", { enumerable: true, get: function() {
        return escape_js_2.encodeXML;
      } });
      Object.defineProperty(exports, "escape", { enumerable: true, get: function() {
        return escape_js_2.escape;
      } });
      Object.defineProperty(exports, "escapeUTF8", { enumerable: true, get: function() {
        return escape_js_2.escapeUTF8;
      } });
      Object.defineProperty(exports, "escapeAttribute", { enumerable: true, get: function() {
        return escape_js_2.escapeAttribute;
      } });
      Object.defineProperty(exports, "escapeText", { enumerable: true, get: function() {
        return escape_js_2.escapeText;
      } });
      var encode_js_2 = require_encode();
      Object.defineProperty(exports, "encodeHTML", { enumerable: true, get: function() {
        return encode_js_2.encodeHTML;
      } });
      Object.defineProperty(exports, "encodeNonAsciiHTML", { enumerable: true, get: function() {
        return encode_js_2.encodeNonAsciiHTML;
      } });
      Object.defineProperty(exports, "encodeHTML4", { enumerable: true, get: function() {
        return encode_js_2.encodeHTML;
      } });
      Object.defineProperty(exports, "encodeHTML5", { enumerable: true, get: function() {
        return encode_js_2.encodeHTML;
      } });
      var decode_js_2 = require_decode();
      Object.defineProperty(exports, "EntityDecoder", { enumerable: true, get: function() {
        return decode_js_2.EntityDecoder;
      } });
      Object.defineProperty(exports, "DecodingMode", { enumerable: true, get: function() {
        return decode_js_2.DecodingMode;
      } });
      Object.defineProperty(exports, "decodeXML", { enumerable: true, get: function() {
        return decode_js_2.decodeXML;
      } });
      Object.defineProperty(exports, "decodeHTML", { enumerable: true, get: function() {
        return decode_js_2.decodeHTML;
      } });
      Object.defineProperty(exports, "decodeHTMLStrict", { enumerable: true, get: function() {
        return decode_js_2.decodeHTMLStrict;
      } });
      Object.defineProperty(exports, "decodeHTMLAttribute", { enumerable: true, get: function() {
        return decode_js_2.decodeHTMLAttribute;
      } });
      Object.defineProperty(exports, "decodeHTML4", { enumerable: true, get: function() {
        return decode_js_2.decodeHTML;
      } });
      Object.defineProperty(exports, "decodeHTML5", { enumerable: true, get: function() {
        return decode_js_2.decodeHTML;
      } });
      Object.defineProperty(exports, "decodeHTML4Strict", { enumerable: true, get: function() {
        return decode_js_2.decodeHTMLStrict;
      } });
      Object.defineProperty(exports, "decodeHTML5Strict", { enumerable: true, get: function() {
        return decode_js_2.decodeHTMLStrict;
      } });
      Object.defineProperty(exports, "decodeXMLStrict", { enumerable: true, get: function() {
        return decode_js_2.decodeXML;
      } });
    }
  });

  // node_modules/.pnpm/dom-serializer@2.0.0/node_modules/dom-serializer/lib/foreignNames.js
  var require_foreignNames = __commonJS({
    "node_modules/.pnpm/dom-serializer@2.0.0/node_modules/dom-serializer/lib/foreignNames.js"(exports) {
      "use strict";
      Object.defineProperty(exports, "__esModule", { value: true });
      exports.attributeNames = exports.elementNames = void 0;
      exports.elementNames = new Map([
        "altGlyph",
        "altGlyphDef",
        "altGlyphItem",
        "animateColor",
        "animateMotion",
        "animateTransform",
        "clipPath",
        "feBlend",
        "feColorMatrix",
        "feComponentTransfer",
        "feComposite",
        "feConvolveMatrix",
        "feDiffuseLighting",
        "feDisplacementMap",
        "feDistantLight",
        "feDropShadow",
        "feFlood",
        "feFuncA",
        "feFuncB",
        "feFuncG",
        "feFuncR",
        "feGaussianBlur",
        "feImage",
        "feMerge",
        "feMergeNode",
        "feMorphology",
        "feOffset",
        "fePointLight",
        "feSpecularLighting",
        "feSpotLight",
        "feTile",
        "feTurbulence",
        "foreignObject",
        "glyphRef",
        "linearGradient",
        "radialGradient",
        "textPath"
      ].map(function(val) {
        return [val.toLowerCase(), val];
      }));
      exports.attributeNames = new Map([
        "definitionURL",
        "attributeName",
        "attributeType",
        "baseFrequency",
        "baseProfile",
        "calcMode",
        "clipPathUnits",
        "diffuseConstant",
        "edgeMode",
        "filterUnits",
        "glyphRef",
        "gradientTransform",
        "gradientUnits",
        "kernelMatrix",
        "kernelUnitLength",
        "keyPoints",
        "keySplines",
        "keyTimes",
        "lengthAdjust",
        "limitingConeAngle",
        "markerHeight",
        "markerUnits",
        "markerWidth",
        "maskContentUnits",
        "maskUnits",
        "numOctaves",
        "pathLength",
        "patternContentUnits",
        "patternTransform",
        "patternUnits",
        "pointsAtX",
        "pointsAtY",
        "pointsAtZ",
        "preserveAlpha",
        "preserveAspectRatio",
        "primitiveUnits",
        "refX",
        "refY",
        "repeatCount",
        "repeatDur",
        "requiredExtensions",
        "requiredFeatures",
        "specularConstant",
        "specularExponent",
        "spreadMethod",
        "startOffset",
        "stdDeviation",
        "stitchTiles",
        "surfaceScale",
        "systemLanguage",
        "tableValues",
        "targetX",
        "targetY",
        "textLength",
        "viewBox",
        "viewTarget",
        "xChannelSelector",
        "yChannelSelector",
        "zoomAndPan"
      ].map(function(val) {
        return [val.toLowerCase(), val];
      }));
    }
  });

  // node_modules/.pnpm/dom-serializer@2.0.0/node_modules/dom-serializer/lib/index.js
  var require_lib4 = __commonJS({
    "node_modules/.pnpm/dom-serializer@2.0.0/node_modules/dom-serializer/lib/index.js"(exports) {
      "use strict";
      var __assign = exports && exports.__assign || function() {
        __assign = Object.assign || function(t) {
          for (var s, i = 1, n = arguments.length; i < n; i++) {
            s = arguments[i];
            for (var p in s) if (Object.prototype.hasOwnProperty.call(s, p))
              t[p] = s[p];
          }
          return t;
        };
        return __assign.apply(this, arguments);
      };
      var __createBinding = exports && exports.__createBinding || (Object.create ? (function(o, m, k, k2) {
        if (k2 === void 0) k2 = k;
        var desc = Object.getOwnPropertyDescriptor(m, k);
        if (!desc || ("get" in desc ? !m.__esModule : desc.writable || desc.configurable)) {
          desc = { enumerable: true, get: function() {
            return m[k];
          } };
        }
        Object.defineProperty(o, k2, desc);
      }) : (function(o, m, k, k2) {
        if (k2 === void 0) k2 = k;
        o[k2] = m[k];
      }));
      var __setModuleDefault = exports && exports.__setModuleDefault || (Object.create ? (function(o, v) {
        Object.defineProperty(o, "default", { enumerable: true, value: v });
      }) : function(o, v) {
        o["default"] = v;
      });
      var __importStar = exports && exports.__importStar || function(mod) {
        if (mod && mod.__esModule) return mod;
        var result = {};
        if (mod != null) {
          for (var k in mod) if (k !== "default" && Object.prototype.hasOwnProperty.call(mod, k)) __createBinding(result, mod, k);
        }
        __setModuleDefault(result, mod);
        return result;
      };
      Object.defineProperty(exports, "__esModule", { value: true });
      exports.render = void 0;
      var ElementType = __importStar(require_lib());
      var entities_1 = require_lib3();
      var foreignNames_js_1 = require_foreignNames();
      var unencodedElements = /* @__PURE__ */ new Set([
        "style",
        "script",
        "xmp",
        "iframe",
        "noembed",
        "noframes",
        "plaintext",
        "noscript"
      ]);
      function replaceQuotes(value) {
        return value.replace(/"/g, "&quot;");
      }
      function formatAttributes(attributes, opts) {
        var _a;
        if (!attributes)
          return;
        var encode = ((_a = opts.encodeEntities) !== null && _a !== void 0 ? _a : opts.decodeEntities) === false ? replaceQuotes : opts.xmlMode || opts.encodeEntities !== "utf8" ? entities_1.encodeXML : entities_1.escapeAttribute;
        return Object.keys(attributes).map(function(key) {
          var _a2, _b;
          var value = (_a2 = attributes[key]) !== null && _a2 !== void 0 ? _a2 : "";
          if (opts.xmlMode === "foreign") {
            key = (_b = foreignNames_js_1.attributeNames.get(key)) !== null && _b !== void 0 ? _b : key;
          }
          if (!opts.emptyAttrs && !opts.xmlMode && value === "") {
            return key;
          }
          return "".concat(key, '="').concat(encode(value), '"');
        }).join(" ");
      }
      var singleTag = /* @__PURE__ */ new Set([
        "area",
        "base",
        "basefont",
        "br",
        "col",
        "command",
        "embed",
        "frame",
        "hr",
        "img",
        "input",
        "isindex",
        "keygen",
        "link",
        "meta",
        "param",
        "source",
        "track",
        "wbr"
      ]);
      function render(node, options) {
        if (options === void 0) {
          options = {};
        }
        var nodes = "length" in node ? node : [node];
        var output = "";
        for (var i = 0; i < nodes.length; i++) {
          output += renderNode(nodes[i], options);
        }
        return output;
      }
      exports.render = render;
      exports.default = render;
      function renderNode(node, options) {
        switch (node.type) {
          case ElementType.Root:
            return render(node.children, options);
          // @ts-expect-error We don't use `Doctype` yet
          case ElementType.Doctype:
          case ElementType.Directive:
            return renderDirective(node);
          case ElementType.Comment:
            return renderComment(node);
          case ElementType.CDATA:
            return renderCdata(node);
          case ElementType.Script:
          case ElementType.Style:
          case ElementType.Tag:
            return renderTag(node, options);
          case ElementType.Text:
            return renderText(node, options);
        }
      }
      var foreignModeIntegrationPoints = /* @__PURE__ */ new Set([
        "mi",
        "mo",
        "mn",
        "ms",
        "mtext",
        "annotation-xml",
        "foreignObject",
        "desc",
        "title"
      ]);
      var foreignElements = /* @__PURE__ */ new Set(["svg", "math"]);
      function renderTag(elem, opts) {
        var _a;
        if (opts.xmlMode === "foreign") {
          elem.name = (_a = foreignNames_js_1.elementNames.get(elem.name)) !== null && _a !== void 0 ? _a : elem.name;
          if (elem.parent && foreignModeIntegrationPoints.has(elem.parent.name)) {
            opts = __assign(__assign({}, opts), { xmlMode: false });
          }
        }
        if (!opts.xmlMode && foreignElements.has(elem.name)) {
          opts = __assign(__assign({}, opts), { xmlMode: "foreign" });
        }
        var tag = "<".concat(elem.name);
        var attribs = formatAttributes(elem.attribs, opts);
        if (attribs) {
          tag += " ".concat(attribs);
        }
        if (elem.children.length === 0 && (opts.xmlMode ? (
          // In XML mode or foreign mode, and user hasn't explicitly turned off self-closing tags
          opts.selfClosingTags !== false
        ) : (
          // User explicitly asked for self-closing tags, even in HTML mode
          opts.selfClosingTags && singleTag.has(elem.name)
        ))) {
          if (!opts.xmlMode)
            tag += " ";
          tag += "/>";
        } else {
          tag += ">";
          if (elem.children.length > 0) {
            tag += render(elem.children, opts);
          }
          if (opts.xmlMode || !singleTag.has(elem.name)) {
            tag += "</".concat(elem.name, ">");
          }
        }
        return tag;
      }
      function renderDirective(elem) {
        return "<".concat(elem.data, ">");
      }
      function renderText(elem, opts) {
        var _a;
        var data = elem.data || "";
        if (((_a = opts.encodeEntities) !== null && _a !== void 0 ? _a : opts.decodeEntities) !== false && !(!opts.xmlMode && elem.parent && unencodedElements.has(elem.parent.name))) {
          data = opts.xmlMode || opts.encodeEntities !== "utf8" ? (0, entities_1.encodeXML)(data) : (0, entities_1.escapeText)(data);
        }
        return data;
      }
      function renderCdata(elem) {
        return "<![CDATA[".concat(elem.children[0].data, "]]>");
      }
      function renderComment(elem) {
        return "<!--".concat(elem.data, "-->");
      }
    }
  });

  // node_modules/.pnpm/domutils@3.2.2/node_modules/domutils/lib/stringify.js
  var require_stringify = __commonJS({
    "node_modules/.pnpm/domutils@3.2.2/node_modules/domutils/lib/stringify.js"(exports) {
      "use strict";
      var __importDefault = exports && exports.__importDefault || function(mod) {
        return mod && mod.__esModule ? mod : { "default": mod };
      };
      Object.defineProperty(exports, "__esModule", { value: true });
      exports.getOuterHTML = getOuterHTML;
      exports.getInnerHTML = getInnerHTML;
      exports.getText = getText;
      exports.textContent = textContent;
      exports.innerText = innerText;
      var domhandler_1 = require_lib2();
      var dom_serializer_1 = __importDefault(require_lib4());
      var domelementtype_1 = require_lib();
      function getOuterHTML(node, options) {
        return (0, dom_serializer_1.default)(node, options);
      }
      function getInnerHTML(node, options) {
        return (0, domhandler_1.hasChildren)(node) ? node.children.map(function(node2) {
          return getOuterHTML(node2, options);
        }).join("") : "";
      }
      function getText(node) {
        if (Array.isArray(node))
          return node.map(getText).join("");
        if ((0, domhandler_1.isTag)(node))
          return node.name === "br" ? "\n" : getText(node.children);
        if ((0, domhandler_1.isCDATA)(node))
          return getText(node.children);
        if ((0, domhandler_1.isText)(node))
          return node.data;
        return "";
      }
      function textContent(node) {
        if (Array.isArray(node))
          return node.map(textContent).join("");
        if ((0, domhandler_1.hasChildren)(node) && !(0, domhandler_1.isComment)(node)) {
          return textContent(node.children);
        }
        if ((0, domhandler_1.isText)(node))
          return node.data;
        return "";
      }
      function innerText(node) {
        if (Array.isArray(node))
          return node.map(innerText).join("");
        if ((0, domhandler_1.hasChildren)(node) && (node.type === domelementtype_1.ElementType.Tag || (0, domhandler_1.isCDATA)(node))) {
          return innerText(node.children);
        }
        if ((0, domhandler_1.isText)(node))
          return node.data;
        return "";
      }
    }
  });

  // node_modules/.pnpm/domutils@3.2.2/node_modules/domutils/lib/traversal.js
  var require_traversal = __commonJS({
    "node_modules/.pnpm/domutils@3.2.2/node_modules/domutils/lib/traversal.js"(exports) {
      "use strict";
      Object.defineProperty(exports, "__esModule", { value: true });
      exports.getChildren = getChildren;
      exports.getParent = getParent;
      exports.getSiblings = getSiblings;
      exports.getAttributeValue = getAttributeValue;
      exports.hasAttrib = hasAttrib;
      exports.getName = getName;
      exports.nextElementSibling = nextElementSibling;
      exports.prevElementSibling = prevElementSibling;
      var domhandler_1 = require_lib2();
      function getChildren(elem) {
        return (0, domhandler_1.hasChildren)(elem) ? elem.children : [];
      }
      function getParent(elem) {
        return elem.parent || null;
      }
      function getSiblings(elem) {
        var _a, _b;
        var parent = getParent(elem);
        if (parent != null)
          return getChildren(parent);
        var siblings = [elem];
        var prev = elem.prev, next = elem.next;
        while (prev != null) {
          siblings.unshift(prev);
          _a = prev, prev = _a.prev;
        }
        while (next != null) {
          siblings.push(next);
          _b = next, next = _b.next;
        }
        return siblings;
      }
      function getAttributeValue(elem, name) {
        var _a;
        return (_a = elem.attribs) === null || _a === void 0 ? void 0 : _a[name];
      }
      function hasAttrib(elem, name) {
        return elem.attribs != null && Object.prototype.hasOwnProperty.call(elem.attribs, name) && elem.attribs[name] != null;
      }
      function getName(elem) {
        return elem.name;
      }
      function nextElementSibling(elem) {
        var _a;
        var next = elem.next;
        while (next !== null && !(0, domhandler_1.isTag)(next))
          _a = next, next = _a.next;
        return next;
      }
      function prevElementSibling(elem) {
        var _a;
        var prev = elem.prev;
        while (prev !== null && !(0, domhandler_1.isTag)(prev))
          _a = prev, prev = _a.prev;
        return prev;
      }
    }
  });

  // node_modules/.pnpm/domutils@3.2.2/node_modules/domutils/lib/manipulation.js
  var require_manipulation = __commonJS({
    "node_modules/.pnpm/domutils@3.2.2/node_modules/domutils/lib/manipulation.js"(exports) {
      "use strict";
      Object.defineProperty(exports, "__esModule", { value: true });
      exports.removeElement = removeElement;
      exports.replaceElement = replaceElement;
      exports.appendChild = appendChild;
      exports.append = append;
      exports.prependChild = prependChild;
      exports.prepend = prepend;
      function removeElement(elem) {
        if (elem.prev)
          elem.prev.next = elem.next;
        if (elem.next)
          elem.next.prev = elem.prev;
        if (elem.parent) {
          var childs = elem.parent.children;
          var childsIndex = childs.lastIndexOf(elem);
          if (childsIndex >= 0) {
            childs.splice(childsIndex, 1);
          }
        }
        elem.next = null;
        elem.prev = null;
        elem.parent = null;
      }
      function replaceElement(elem, replacement) {
        var prev = replacement.prev = elem.prev;
        if (prev) {
          prev.next = replacement;
        }
        var next = replacement.next = elem.next;
        if (next) {
          next.prev = replacement;
        }
        var parent = replacement.parent = elem.parent;
        if (parent) {
          var childs = parent.children;
          childs[childs.lastIndexOf(elem)] = replacement;
          elem.parent = null;
        }
      }
      function appendChild(parent, child) {
        removeElement(child);
        child.next = null;
        child.parent = parent;
        if (parent.children.push(child) > 1) {
          var sibling = parent.children[parent.children.length - 2];
          sibling.next = child;
          child.prev = sibling;
        } else {
          child.prev = null;
        }
      }
      function append(elem, next) {
        removeElement(next);
        var parent = elem.parent;
        var currNext = elem.next;
        next.next = currNext;
        next.prev = elem;
        elem.next = next;
        next.parent = parent;
        if (currNext) {
          currNext.prev = next;
          if (parent) {
            var childs = parent.children;
            childs.splice(childs.lastIndexOf(currNext), 0, next);
          }
        } else if (parent) {
          parent.children.push(next);
        }
      }
      function prependChild(parent, child) {
        removeElement(child);
        child.parent = parent;
        child.prev = null;
        if (parent.children.unshift(child) !== 1) {
          var sibling = parent.children[1];
          sibling.prev = child;
          child.next = sibling;
        } else {
          child.next = null;
        }
      }
      function prepend(elem, prev) {
        removeElement(prev);
        var parent = elem.parent;
        if (parent) {
          var childs = parent.children;
          childs.splice(childs.indexOf(elem), 0, prev);
        }
        if (elem.prev) {
          elem.prev.next = prev;
        }
        prev.parent = parent;
        prev.prev = elem.prev;
        prev.next = elem;
        elem.prev = prev;
      }
    }
  });

  // node_modules/.pnpm/domutils@3.2.2/node_modules/domutils/lib/querying.js
  var require_querying = __commonJS({
    "node_modules/.pnpm/domutils@3.2.2/node_modules/domutils/lib/querying.js"(exports) {
      "use strict";
      Object.defineProperty(exports, "__esModule", { value: true });
      exports.filter = filter;
      exports.find = find;
      exports.findOneChild = findOneChild;
      exports.findOne = findOne;
      exports.existsOne = existsOne;
      exports.findAll = findAll;
      var domhandler_1 = require_lib2();
      function filter(test, node, recurse, limit) {
        if (recurse === void 0) {
          recurse = true;
        }
        if (limit === void 0) {
          limit = Infinity;
        }
        return find(test, Array.isArray(node) ? node : [node], recurse, limit);
      }
      function find(test, nodes, recurse, limit) {
        var result = [];
        var nodeStack = [Array.isArray(nodes) ? nodes : [nodes]];
        var indexStack = [0];
        for (; ; ) {
          if (indexStack[0] >= nodeStack[0].length) {
            if (indexStack.length === 1) {
              return result;
            }
            nodeStack.shift();
            indexStack.shift();
            continue;
          }
          var elem = nodeStack[0][indexStack[0]++];
          if (test(elem)) {
            result.push(elem);
            if (--limit <= 0)
              return result;
          }
          if (recurse && (0, domhandler_1.hasChildren)(elem) && elem.children.length > 0) {
            indexStack.unshift(0);
            nodeStack.unshift(elem.children);
          }
        }
      }
      function findOneChild(test, nodes) {
        return nodes.find(test);
      }
      function findOne(test, nodes, recurse) {
        if (recurse === void 0) {
          recurse = true;
        }
        var searchedNodes = Array.isArray(nodes) ? nodes : [nodes];
        for (var i = 0; i < searchedNodes.length; i++) {
          var node = searchedNodes[i];
          if ((0, domhandler_1.isTag)(node) && test(node)) {
            return node;
          }
          if (recurse && (0, domhandler_1.hasChildren)(node) && node.children.length > 0) {
            var found = findOne(test, node.children, true);
            if (found)
              return found;
          }
        }
        return null;
      }
      function existsOne(test, nodes) {
        return (Array.isArray(nodes) ? nodes : [nodes]).some(function(node) {
          return (0, domhandler_1.isTag)(node) && test(node) || (0, domhandler_1.hasChildren)(node) && existsOne(test, node.children);
        });
      }
      function findAll(test, nodes) {
        var result = [];
        var nodeStack = [Array.isArray(nodes) ? nodes : [nodes]];
        var indexStack = [0];
        for (; ; ) {
          if (indexStack[0] >= nodeStack[0].length) {
            if (nodeStack.length === 1) {
              return result;
            }
            nodeStack.shift();
            indexStack.shift();
            continue;
          }
          var elem = nodeStack[0][indexStack[0]++];
          if ((0, domhandler_1.isTag)(elem) && test(elem))
            result.push(elem);
          if ((0, domhandler_1.hasChildren)(elem) && elem.children.length > 0) {
            indexStack.unshift(0);
            nodeStack.unshift(elem.children);
          }
        }
      }
    }
  });

  // node_modules/.pnpm/domutils@3.2.2/node_modules/domutils/lib/legacy.js
  var require_legacy = __commonJS({
    "node_modules/.pnpm/domutils@3.2.2/node_modules/domutils/lib/legacy.js"(exports) {
      "use strict";
      Object.defineProperty(exports, "__esModule", { value: true });
      exports.testElement = testElement;
      exports.getElements = getElements;
      exports.getElementById = getElementById;
      exports.getElementsByTagName = getElementsByTagName;
      exports.getElementsByClassName = getElementsByClassName;
      exports.getElementsByTagType = getElementsByTagType;
      var domhandler_1 = require_lib2();
      var querying_js_1 = require_querying();
      var Checks = {
        tag_name: function(name) {
          if (typeof name === "function") {
            return function(elem) {
              return (0, domhandler_1.isTag)(elem) && name(elem.name);
            };
          } else if (name === "*") {
            return domhandler_1.isTag;
          }
          return function(elem) {
            return (0, domhandler_1.isTag)(elem) && elem.name === name;
          };
        },
        tag_type: function(type) {
          if (typeof type === "function") {
            return function(elem) {
              return type(elem.type);
            };
          }
          return function(elem) {
            return elem.type === type;
          };
        },
        tag_contains: function(data) {
          if (typeof data === "function") {
            return function(elem) {
              return (0, domhandler_1.isText)(elem) && data(elem.data);
            };
          }
          return function(elem) {
            return (0, domhandler_1.isText)(elem) && elem.data === data;
          };
        }
      };
      function getAttribCheck(attrib, value) {
        if (typeof value === "function") {
          return function(elem) {
            return (0, domhandler_1.isTag)(elem) && value(elem.attribs[attrib]);
          };
        }
        return function(elem) {
          return (0, domhandler_1.isTag)(elem) && elem.attribs[attrib] === value;
        };
      }
      function combineFuncs(a, b) {
        return function(elem) {
          return a(elem) || b(elem);
        };
      }
      function compileTest(options) {
        var funcs = Object.keys(options).map(function(key) {
          var value = options[key];
          return Object.prototype.hasOwnProperty.call(Checks, key) ? Checks[key](value) : getAttribCheck(key, value);
        });
        return funcs.length === 0 ? null : funcs.reduce(combineFuncs);
      }
      function testElement(options, node) {
        var test = compileTest(options);
        return test ? test(node) : true;
      }
      function getElements(options, nodes, recurse, limit) {
        if (limit === void 0) {
          limit = Infinity;
        }
        var test = compileTest(options);
        return test ? (0, querying_js_1.filter)(test, nodes, recurse, limit) : [];
      }
      function getElementById(id, nodes, recurse) {
        if (recurse === void 0) {
          recurse = true;
        }
        if (!Array.isArray(nodes))
          nodes = [nodes];
        return (0, querying_js_1.findOne)(getAttribCheck("id", id), nodes, recurse);
      }
      function getElementsByTagName(tagName, nodes, recurse, limit) {
        if (recurse === void 0) {
          recurse = true;
        }
        if (limit === void 0) {
          limit = Infinity;
        }
        return (0, querying_js_1.filter)(Checks["tag_name"](tagName), nodes, recurse, limit);
      }
      function getElementsByClassName(className, nodes, recurse, limit) {
        if (recurse === void 0) {
          recurse = true;
        }
        if (limit === void 0) {
          limit = Infinity;
        }
        return (0, querying_js_1.filter)(getAttribCheck("class", className), nodes, recurse, limit);
      }
      function getElementsByTagType(type, nodes, recurse, limit) {
        if (recurse === void 0) {
          recurse = true;
        }
        if (limit === void 0) {
          limit = Infinity;
        }
        return (0, querying_js_1.filter)(Checks["tag_type"](type), nodes, recurse, limit);
      }
    }
  });

  // node_modules/.pnpm/domutils@3.2.2/node_modules/domutils/lib/helpers.js
  var require_helpers = __commonJS({
    "node_modules/.pnpm/domutils@3.2.2/node_modules/domutils/lib/helpers.js"(exports) {
      "use strict";
      Object.defineProperty(exports, "__esModule", { value: true });
      exports.DocumentPosition = void 0;
      exports.removeSubsets = removeSubsets;
      exports.compareDocumentPosition = compareDocumentPosition;
      exports.uniqueSort = uniqueSort;
      var domhandler_1 = require_lib2();
      function removeSubsets(nodes) {
        var idx = nodes.length;
        while (--idx >= 0) {
          var node = nodes[idx];
          if (idx > 0 && nodes.lastIndexOf(node, idx - 1) >= 0) {
            nodes.splice(idx, 1);
            continue;
          }
          for (var ancestor = node.parent; ancestor; ancestor = ancestor.parent) {
            if (nodes.includes(ancestor)) {
              nodes.splice(idx, 1);
              break;
            }
          }
        }
        return nodes;
      }
      var DocumentPosition;
      (function(DocumentPosition2) {
        DocumentPosition2[DocumentPosition2["DISCONNECTED"] = 1] = "DISCONNECTED";
        DocumentPosition2[DocumentPosition2["PRECEDING"] = 2] = "PRECEDING";
        DocumentPosition2[DocumentPosition2["FOLLOWING"] = 4] = "FOLLOWING";
        DocumentPosition2[DocumentPosition2["CONTAINS"] = 8] = "CONTAINS";
        DocumentPosition2[DocumentPosition2["CONTAINED_BY"] = 16] = "CONTAINED_BY";
      })(DocumentPosition || (exports.DocumentPosition = DocumentPosition = {}));
      function compareDocumentPosition(nodeA, nodeB) {
        var aParents = [];
        var bParents = [];
        if (nodeA === nodeB) {
          return 0;
        }
        var current = (0, domhandler_1.hasChildren)(nodeA) ? nodeA : nodeA.parent;
        while (current) {
          aParents.unshift(current);
          current = current.parent;
        }
        current = (0, domhandler_1.hasChildren)(nodeB) ? nodeB : nodeB.parent;
        while (current) {
          bParents.unshift(current);
          current = current.parent;
        }
        var maxIdx = Math.min(aParents.length, bParents.length);
        var idx = 0;
        while (idx < maxIdx && aParents[idx] === bParents[idx]) {
          idx++;
        }
        if (idx === 0) {
          return DocumentPosition.DISCONNECTED;
        }
        var sharedParent = aParents[idx - 1];
        var siblings = sharedParent.children;
        var aSibling = aParents[idx];
        var bSibling = bParents[idx];
        if (siblings.indexOf(aSibling) > siblings.indexOf(bSibling)) {
          if (sharedParent === nodeB) {
            return DocumentPosition.FOLLOWING | DocumentPosition.CONTAINED_BY;
          }
          return DocumentPosition.FOLLOWING;
        }
        if (sharedParent === nodeA) {
          return DocumentPosition.PRECEDING | DocumentPosition.CONTAINS;
        }
        return DocumentPosition.PRECEDING;
      }
      function uniqueSort(nodes) {
        nodes = nodes.filter(function(node, i, arr) {
          return !arr.includes(node, i + 1);
        });
        nodes.sort(function(a, b) {
          var relative = compareDocumentPosition(a, b);
          if (relative & DocumentPosition.PRECEDING) {
            return -1;
          } else if (relative & DocumentPosition.FOLLOWING) {
            return 1;
          }
          return 0;
        });
        return nodes;
      }
    }
  });

  // node_modules/.pnpm/domutils@3.2.2/node_modules/domutils/lib/feeds.js
  var require_feeds = __commonJS({
    "node_modules/.pnpm/domutils@3.2.2/node_modules/domutils/lib/feeds.js"(exports) {
      "use strict";
      Object.defineProperty(exports, "__esModule", { value: true });
      exports.getFeed = getFeed;
      var stringify_js_1 = require_stringify();
      var legacy_js_1 = require_legacy();
      function getFeed(doc) {
        var feedRoot = getOneElement(isValidFeed, doc);
        return !feedRoot ? null : feedRoot.name === "feed" ? getAtomFeed(feedRoot) : getRssFeed(feedRoot);
      }
      function getAtomFeed(feedRoot) {
        var _a;
        var childs = feedRoot.children;
        var feed = {
          type: "atom",
          items: (0, legacy_js_1.getElementsByTagName)("entry", childs).map(function(item) {
            var _a2;
            var children2 = item.children;
            var entry = { media: getMediaElements(children2) };
            addConditionally(entry, "id", "id", children2);
            addConditionally(entry, "title", "title", children2);
            var href2 = (_a2 = getOneElement("link", children2)) === null || _a2 === void 0 ? void 0 : _a2.attribs["href"];
            if (href2) {
              entry.link = href2;
            }
            var description = fetch("summary", children2) || fetch("content", children2);
            if (description) {
              entry.description = description;
            }
            var pubDate = fetch("updated", children2);
            if (pubDate) {
              entry.pubDate = new Date(pubDate);
            }
            return entry;
          })
        };
        addConditionally(feed, "id", "id", childs);
        addConditionally(feed, "title", "title", childs);
        var href = (_a = getOneElement("link", childs)) === null || _a === void 0 ? void 0 : _a.attribs["href"];
        if (href) {
          feed.link = href;
        }
        addConditionally(feed, "description", "subtitle", childs);
        var updated = fetch("updated", childs);
        if (updated) {
          feed.updated = new Date(updated);
        }
        addConditionally(feed, "author", "email", childs, true);
        return feed;
      }
      function getRssFeed(feedRoot) {
        var _a, _b;
        var childs = (_b = (_a = getOneElement("channel", feedRoot.children)) === null || _a === void 0 ? void 0 : _a.children) !== null && _b !== void 0 ? _b : [];
        var feed = {
          type: feedRoot.name.substr(0, 3),
          id: "",
          items: (0, legacy_js_1.getElementsByTagName)("item", feedRoot.children).map(function(item) {
            var children2 = item.children;
            var entry = { media: getMediaElements(children2) };
            addConditionally(entry, "id", "guid", children2);
            addConditionally(entry, "title", "title", children2);
            addConditionally(entry, "link", "link", children2);
            addConditionally(entry, "description", "description", children2);
            var pubDate = fetch("pubDate", children2) || fetch("dc:date", children2);
            if (pubDate)
              entry.pubDate = new Date(pubDate);
            return entry;
          })
        };
        addConditionally(feed, "title", "title", childs);
        addConditionally(feed, "link", "link", childs);
        addConditionally(feed, "description", "description", childs);
        var updated = fetch("lastBuildDate", childs);
        if (updated) {
          feed.updated = new Date(updated);
        }
        addConditionally(feed, "author", "managingEditor", childs, true);
        return feed;
      }
      var MEDIA_KEYS_STRING = ["url", "type", "lang"];
      var MEDIA_KEYS_INT = [
        "fileSize",
        "bitrate",
        "framerate",
        "samplingrate",
        "channels",
        "duration",
        "height",
        "width"
      ];
      function getMediaElements(where) {
        return (0, legacy_js_1.getElementsByTagName)("media:content", where).map(function(elem) {
          var attribs = elem.attribs;
          var media2 = {
            medium: attribs["medium"],
            isDefault: !!attribs["isDefault"]
          };
          for (var _i = 0, MEDIA_KEYS_STRING_1 = MEDIA_KEYS_STRING; _i < MEDIA_KEYS_STRING_1.length; _i++) {
            var attrib = MEDIA_KEYS_STRING_1[_i];
            if (attribs[attrib]) {
              media2[attrib] = attribs[attrib];
            }
          }
          for (var _a = 0, MEDIA_KEYS_INT_1 = MEDIA_KEYS_INT; _a < MEDIA_KEYS_INT_1.length; _a++) {
            var attrib = MEDIA_KEYS_INT_1[_a];
            if (attribs[attrib]) {
              media2[attrib] = parseInt(attribs[attrib], 10);
            }
          }
          if (attribs["expression"]) {
            media2.expression = attribs["expression"];
          }
          return media2;
        });
      }
      function getOneElement(tagName, node) {
        return (0, legacy_js_1.getElementsByTagName)(tagName, node, true, 1)[0];
      }
      function fetch(tagName, where, recurse) {
        if (recurse === void 0) {
          recurse = false;
        }
        return (0, stringify_js_1.textContent)((0, legacy_js_1.getElementsByTagName)(tagName, where, recurse, 1)).trim();
      }
      function addConditionally(obj, prop, tagName, where, recurse) {
        if (recurse === void 0) {
          recurse = false;
        }
        var val = fetch(tagName, where, recurse);
        if (val)
          obj[prop] = val;
      }
      function isValidFeed(value) {
        return value === "rss" || value === "feed" || value === "rdf:RDF";
      }
    }
  });

  // node_modules/.pnpm/domutils@3.2.2/node_modules/domutils/lib/index.js
  var require_lib5 = __commonJS({
    "node_modules/.pnpm/domutils@3.2.2/node_modules/domutils/lib/index.js"(exports) {
      "use strict";
      var __createBinding = exports && exports.__createBinding || (Object.create ? (function(o, m, k, k2) {
        if (k2 === void 0) k2 = k;
        var desc = Object.getOwnPropertyDescriptor(m, k);
        if (!desc || ("get" in desc ? !m.__esModule : desc.writable || desc.configurable)) {
          desc = { enumerable: true, get: function() {
            return m[k];
          } };
        }
        Object.defineProperty(o, k2, desc);
      }) : (function(o, m, k, k2) {
        if (k2 === void 0) k2 = k;
        o[k2] = m[k];
      }));
      var __exportStar = exports && exports.__exportStar || function(m, exports2) {
        for (var p in m) if (p !== "default" && !Object.prototype.hasOwnProperty.call(exports2, p)) __createBinding(exports2, m, p);
      };
      Object.defineProperty(exports, "__esModule", { value: true });
      exports.hasChildren = exports.isDocument = exports.isComment = exports.isText = exports.isCDATA = exports.isTag = void 0;
      __exportStar(require_stringify(), exports);
      __exportStar(require_traversal(), exports);
      __exportStar(require_manipulation(), exports);
      __exportStar(require_querying(), exports);
      __exportStar(require_legacy(), exports);
      __exportStar(require_helpers(), exports);
      __exportStar(require_feeds(), exports);
      var domhandler_1 = require_lib2();
      Object.defineProperty(exports, "isTag", { enumerable: true, get: function() {
        return domhandler_1.isTag;
      } });
      Object.defineProperty(exports, "isCDATA", { enumerable: true, get: function() {
        return domhandler_1.isCDATA;
      } });
      Object.defineProperty(exports, "isText", { enumerable: true, get: function() {
        return domhandler_1.isText;
      } });
      Object.defineProperty(exports, "isComment", { enumerable: true, get: function() {
        return domhandler_1.isComment;
      } });
      Object.defineProperty(exports, "isDocument", { enumerable: true, get: function() {
        return domhandler_1.isDocument;
      } });
      Object.defineProperty(exports, "hasChildren", { enumerable: true, get: function() {
        return domhandler_1.hasChildren;
      } });
    }
  });

  // node_modules/.pnpm/boolbase@1.0.0/node_modules/boolbase/index.js
  var require_boolbase = __commonJS({
    "node_modules/.pnpm/boolbase@1.0.0/node_modules/boolbase/index.js"(exports, module) {
      module.exports = {
        trueFunc: function trueFunc() {
          return true;
        },
        falseFunc: function falseFunc() {
          return false;
        }
      };
    }
  });

  // node_modules/.pnpm/css-what@8.1.0/node_modules/css-what/dist/types.js
  var SelectorType, IgnoreCaseMode, AttributeAction;
  var init_types = __esm({
    "node_modules/.pnpm/css-what@8.1.0/node_modules/css-what/dist/types.js"() {
      (function(SelectorType2) {
        SelectorType2["Attribute"] = "attribute";
        SelectorType2["Pseudo"] = "pseudo";
        SelectorType2["PseudoElement"] = "pseudo-element";
        SelectorType2["Tag"] = "tag";
        SelectorType2["Universal"] = "universal";
        SelectorType2["Adjacent"] = "adjacent";
        SelectorType2["Child"] = "child";
        SelectorType2["Descendant"] = "descendant";
        SelectorType2["Parent"] = "parent";
        SelectorType2["Sibling"] = "sibling";
        SelectorType2["ColumnCombinator"] = "column-combinator";
      })(SelectorType || (SelectorType = {}));
      IgnoreCaseMode = {
        Unknown: null,
        QuirksMode: "quirks",
        IgnoreCase: true,
        CaseSensitive: false
      };
      (function(AttributeAction2) {
        AttributeAction2["Any"] = "any";
        AttributeAction2["Element"] = "element";
        AttributeAction2["End"] = "end";
        AttributeAction2["Equals"] = "equals";
        AttributeAction2["Exists"] = "exists";
        AttributeAction2["Hyphen"] = "hyphen";
        AttributeAction2["Not"] = "not";
        AttributeAction2["Start"] = "start";
      })(AttributeAction || (AttributeAction = {}));
    }
  });

  // node_modules/.pnpm/css-what@8.1.0/node_modules/css-what/dist/parse.js
  function isTraversal(selector) {
    switch (selector.type) {
      case SelectorType.Adjacent:
      case SelectorType.Child:
      case SelectorType.Descendant:
      case SelectorType.Parent:
      case SelectorType.Sibling:
      case SelectorType.ColumnCombinator: {
        return true;
      }
      case SelectorType.Attribute:
      case SelectorType.Pseudo:
      case SelectorType.PseudoElement:
      case SelectorType.Tag:
      case SelectorType.Universal: {
        return false;
      }
    }
  }
  function funescape(_, escaped, escapedWhitespace) {
    const codePoint = Number.parseInt(escaped, 16);
    if (Number.isNaN(codePoint) || escapedWhitespace) {
      return escaped;
    }
    if (codePoint === 0 || codePoint > 1114111) {
      return "�";
    }
    return String.fromCodePoint(codePoint);
  }
  function unescapeCSS(cssString) {
    return cssString.replace(reEscape, funescape);
  }
  function isQuote(c) {
    return c === CharCode.SingleQuote || c === CharCode.DoubleQuote;
  }
  function isWhitespace(c) {
    return (
      // eslint-disable-next-line unicorn/prefer-includes-over-repeated-comparisons -- hot-path parser predicate; `.includes()` allocates an array per call
      c === CharCode.Space || c === CharCode.Tab || c === CharCode.NewLine || c === CharCode.FormFeed || c === CharCode.CarriageReturn
    );
  }
  function parse(selector) {
    const subselects = [];
    const endIndex = parseSelector(subselects, selector, 0);
    if (endIndex < selector.length) {
      throw new Error(`Unmatched selector: ${selector.slice(endIndex)}`);
    }
    return subselects;
  }
  function parseSelector(subselects, selector, selectorIndex) {
    let tokens = [];
    function getName(offset) {
      const match = selector.slice(selectorIndex + offset).match(reName);
      if (!match) {
        throw new Error(`Expected name, found ${selector.slice(selectorIndex)}`);
      }
      const [name] = match;
      selectorIndex += offset + name.length;
      return unescapeCSS(name);
    }
    function stripWhitespace(offset) {
      selectorIndex += offset;
      while (selectorIndex < selector.length && isWhitespace(selector.charCodeAt(selectorIndex))) {
        selectorIndex++;
      }
    }
    function readValueWithParenthesis() {
      selectorIndex += 1;
      const start = selectorIndex;
      for (let counter = 1; selectorIndex < selector.length; selectorIndex++) {
        switch (selector.charCodeAt(selectorIndex)) {
          case CharCode.BackSlash: {
            selectorIndex += 1;
            break;
          }
          case CharCode.LeftParenthesis: {
            counter += 1;
            break;
          }
          case CharCode.RightParenthesis: {
            counter -= 1;
            if (counter === 0) {
              return unescapeCSS(selector.slice(start, selectorIndex++));
            }
            break;
          }
        }
      }
      throw new Error("Parenthesis not matched");
    }
    function ensureNotTraversal() {
      if (tokens.length > 0 && isTraversal(tokens[tokens.length - 1])) {
        throw new Error("Did not expect successive traversals.");
      }
    }
    function addTraversal(type) {
      if (tokens.length > 0 && tokens[tokens.length - 1].type === SelectorType.Descendant) {
        tokens[tokens.length - 1].type = type;
        return;
      }
      ensureNotTraversal();
      tokens.push({ type });
    }
    function addSpecialAttribute(name, action) {
      tokens.push({
        type: SelectorType.Attribute,
        name,
        action,
        value: getName(1),
        namespace: null,
        ignoreCase: "quirks"
      });
    }
    function finalizeSubselector() {
      if (tokens.length > 0 && tokens[tokens.length - 1].type === SelectorType.Descendant) {
        tokens.pop();
      }
      if (tokens.length === 0) {
        throw new Error("Empty sub-selector");
      }
      subselects.push(tokens);
    }
    stripWhitespace(0);
    if (selector.length === selectorIndex) {
      return selectorIndex;
    }
    const stack = [];
    loop: while (selectorIndex < selector.length) {
      const firstChar = selector.charCodeAt(selectorIndex);
      switch (firstChar) {
        // Whitespace
        case CharCode.Space:
        case CharCode.Tab:
        case CharCode.NewLine:
        case CharCode.FormFeed:
        case CharCode.CarriageReturn: {
          if (tokens.length === 0 || tokens[0].type !== SelectorType.Descendant) {
            ensureNotTraversal();
            tokens.push({ type: SelectorType.Descendant });
          }
          stripWhitespace(1);
          break;
        }
        // Traversals
        case CharCode.GreaterThan: {
          addTraversal(SelectorType.Child);
          stripWhitespace(1);
          break;
        }
        case CharCode.LessThan: {
          addTraversal(SelectorType.Parent);
          stripWhitespace(1);
          break;
        }
        case CharCode.Tilde: {
          addTraversal(SelectorType.Sibling);
          stripWhitespace(1);
          break;
        }
        case CharCode.Plus: {
          addTraversal(SelectorType.Adjacent);
          stripWhitespace(1);
          break;
        }
        // Special attribute selectors: .class, #id
        case CharCode.Period: {
          addSpecialAttribute("class", AttributeAction.Element);
          break;
        }
        case CharCode.Hash: {
          addSpecialAttribute("id", AttributeAction.Equals);
          break;
        }
        case CharCode.LeftSquareBracket: {
          stripWhitespace(1);
          let name;
          let namespace = null;
          if (selector.charCodeAt(selectorIndex) === CharCode.Pipe) {
            name = getName(1);
          } else if (selector.startsWith("*|", selectorIndex)) {
            namespace = "*";
            name = getName(2);
          } else {
            name = getName(0);
            if (selector.charCodeAt(selectorIndex) === CharCode.Pipe && selector.charCodeAt(selectorIndex + 1) !== CharCode.Equal) {
              namespace = name;
              name = getName(1);
            }
          }
          while (selector.charCodeAt(selectorIndex) === CharCode.Colon) {
            name += `:${getName(1)}`;
          }
          stripWhitespace(0);
          let action = AttributeAction.Exists;
          const possibleAction = actionTypes.get(selector.charCodeAt(selectorIndex));
          if (possibleAction) {
            action = possibleAction;
            if (selector.charCodeAt(selectorIndex + 1) !== CharCode.Equal) {
              throw new Error("Expected `=`");
            }
            stripWhitespace(2);
          } else if (selector.charCodeAt(selectorIndex) === CharCode.Equal) {
            action = AttributeAction.Equals;
            stripWhitespace(1);
          }
          let value = "";
          let ignoreCase = null;
          if (action !== "exists") {
            if (isQuote(selector.charCodeAt(selectorIndex))) {
              const quote = selector.charCodeAt(selectorIndex);
              selectorIndex += 1;
              const sectionStart = selectorIndex;
              while (selectorIndex < selector.length && selector.charCodeAt(selectorIndex) !== quote) {
                selectorIndex += // Skip next character if it is escaped
                selector.charCodeAt(selectorIndex) === CharCode.BackSlash ? 2 : 1;
              }
              if (selector.charCodeAt(selectorIndex) !== quote) {
                throw new Error("Attribute value didn't end");
              }
              value = unescapeCSS(selector.slice(sectionStart, selectorIndex));
              selectorIndex += 1;
            } else {
              const valueStart = selectorIndex;
              while (selectorIndex < selector.length && !isWhitespace(selector.charCodeAt(selectorIndex)) && selector.charCodeAt(selectorIndex) !== CharCode.RightSquareBracket) {
                selectorIndex += // Skip next character if it is escaped
                selector.charCodeAt(selectorIndex) === CharCode.BackSlash ? 2 : 1;
              }
              value = unescapeCSS(selector.slice(valueStart, selectorIndex));
            }
            stripWhitespace(0);
            switch (selector.charCodeAt(selectorIndex) | 32) {
              // If the forceIgnore flag is set (either `i` or `s`), use that value
              case CharCode.LowerI: {
                ignoreCase = true;
                stripWhitespace(1);
                break;
              }
              case CharCode.LowerS: {
                ignoreCase = false;
                stripWhitespace(1);
                break;
              }
            }
          }
          if (selector.charCodeAt(selectorIndex) !== CharCode.RightSquareBracket) {
            throw new Error("Attribute selector didn't terminate");
          }
          selectorIndex += 1;
          const attributeSelector = {
            type: SelectorType.Attribute,
            name,
            action,
            value,
            namespace,
            ignoreCase
          };
          tokens.push(attributeSelector);
          break;
        }
        case CharCode.Colon: {
          if (selector.charCodeAt(selectorIndex + 1) === CharCode.Colon) {
            tokens.push({
              type: SelectorType.PseudoElement,
              name: getName(2).toLowerCase(),
              data: selector.charCodeAt(selectorIndex) === CharCode.LeftParenthesis ? readValueWithParenthesis() : null
            });
            break;
          }
          const name = getName(1).toLowerCase();
          if (pseudosToPseudoElements.has(name)) {
            tokens.push({
              type: SelectorType.PseudoElement,
              name,
              data: null
            });
            break;
          }
          let data = null;
          if (selector.charCodeAt(selectorIndex) === CharCode.LeftParenthesis) {
            if (unpackPseudos.has(name)) {
              if (isQuote(selector.charCodeAt(selectorIndex + 1))) {
                throw new Error(`Pseudo-selector ${name} cannot be quoted`);
              }
              data = [];
              stripWhitespace(1);
              if (selectorIndex === selector.length) {
                throw new Error(`Missing closing parenthesis in :${name} (${selector})`);
              }
            } else {
              data = readValueWithParenthesis();
              if (stripQuotesFromPseudos.has(name)) {
                const quot = data.charCodeAt(0);
                if (quot === data.charCodeAt(data.length - 1) && isQuote(quot)) {
                  data = data.slice(1, -1);
                }
              }
              data = unescapeCSS(data);
            }
          }
          tokens.push({ type: SelectorType.Pseudo, name, data });
          if (Array.isArray(data)) {
            stack.push({ subselects, tokens, name });
            subselects = data;
            tokens = [];
          }
          break;
        }
        case CharCode.Comma: {
          finalizeSubselector();
          tokens = [];
          stripWhitespace(1);
          break;
        }
        default: {
          if (selector.startsWith("/*", selectorIndex)) {
            const endIndex = selector.indexOf("*/", selectorIndex + 2);
            if (endIndex === -1) {
              throw new Error("Comment was not terminated");
            }
            selectorIndex = endIndex + 2;
            if (tokens.length === 0) {
              stripWhitespace(0);
            }
            break;
          }
          let namespace = null;
          let name;
          if (firstChar === CharCode.Asterisk) {
            selectorIndex += 1;
            name = "*";
          } else if (firstChar === CharCode.Pipe) {
            name = "";
            if (selector.charCodeAt(selectorIndex + 1) === CharCode.Pipe) {
              addTraversal(SelectorType.ColumnCombinator);
              stripWhitespace(2);
              break;
            }
          } else if (reName.test(selector.slice(selectorIndex))) {
            name = getName(0);
          } else if (stack.length > 0 && firstChar === CharCode.RightParenthesis) {
            finalizeSubselector();
            ({ subselects, tokens } = stack[stack.length - 1]);
            stack.pop();
            selectorIndex += 1;
            break;
          } else {
            break loop;
          }
          if (selector.charCodeAt(selectorIndex) === CharCode.Pipe && selector.charCodeAt(selectorIndex + 1) !== CharCode.Pipe) {
            namespace = name;
            if (selector.charCodeAt(selectorIndex + 1) === CharCode.Asterisk) {
              name = "*";
              selectorIndex += 2;
            } else {
              name = getName(1);
            }
          }
          tokens.push(name === "*" ? { type: SelectorType.Universal, namespace } : { type: SelectorType.Tag, name, namespace });
        }
      }
    }
    finalizeSubselector();
    if (stack.length > 0) {
      throw new Error(`Missing closing parenthesis in :${stack[stack.length - 1].name} (${selector})`);
    }
    return selectorIndex;
  }
  var reName, reEscape, CharCode, actionTypes, unpackPseudos, pseudosToPseudoElements, stripQuotesFromPseudos;
  var init_parse = __esm({
    "node_modules/.pnpm/css-what@8.1.0/node_modules/css-what/dist/parse.js"() {
      init_types();
      reName = /^[^#\\{}@(]?(?:\\(?:[\da-f]{1,6}\s?|.)|[\w\u00B0-\uFFFF-])+/;
      reEscape = /\\([\da-f]{1,6}\s?|(\s)|.)/gi;
      (function(CharCode2) {
        CharCode2[CharCode2["LeftParenthesis"] = 40] = "LeftParenthesis";
        CharCode2[CharCode2["RightParenthesis"] = 41] = "RightParenthesis";
        CharCode2[CharCode2["LeftSquareBracket"] = 91] = "LeftSquareBracket";
        CharCode2[CharCode2["RightSquareBracket"] = 93] = "RightSquareBracket";
        CharCode2[CharCode2["Comma"] = 44] = "Comma";
        CharCode2[CharCode2["Period"] = 46] = "Period";
        CharCode2[CharCode2["Colon"] = 58] = "Colon";
        CharCode2[CharCode2["SingleQuote"] = 39] = "SingleQuote";
        CharCode2[CharCode2["DoubleQuote"] = 34] = "DoubleQuote";
        CharCode2[CharCode2["Plus"] = 43] = "Plus";
        CharCode2[CharCode2["Tilde"] = 126] = "Tilde";
        CharCode2[CharCode2["QuestionMark"] = 63] = "QuestionMark";
        CharCode2[CharCode2["ExclamationMark"] = 33] = "ExclamationMark";
        CharCode2[CharCode2["Slash"] = 47] = "Slash";
        CharCode2[CharCode2["Equal"] = 61] = "Equal";
        CharCode2[CharCode2["Dollar"] = 36] = "Dollar";
        CharCode2[CharCode2["Pipe"] = 124] = "Pipe";
        CharCode2[CharCode2["Circumflex"] = 94] = "Circumflex";
        CharCode2[CharCode2["Asterisk"] = 42] = "Asterisk";
        CharCode2[CharCode2["GreaterThan"] = 62] = "GreaterThan";
        CharCode2[CharCode2["LessThan"] = 60] = "LessThan";
        CharCode2[CharCode2["Hash"] = 35] = "Hash";
        CharCode2[CharCode2["LowerI"] = 105] = "LowerI";
        CharCode2[CharCode2["LowerS"] = 115] = "LowerS";
        CharCode2[CharCode2["BackSlash"] = 92] = "BackSlash";
        CharCode2[CharCode2["Space"] = 32] = "Space";
        CharCode2[CharCode2["Tab"] = 9] = "Tab";
        CharCode2[CharCode2["NewLine"] = 10] = "NewLine";
        CharCode2[CharCode2["FormFeed"] = 12] = "FormFeed";
        CharCode2[CharCode2["CarriageReturn"] = 13] = "CarriageReturn";
      })(CharCode || (CharCode = {}));
      actionTypes = /* @__PURE__ */ new Map([
        [CharCode.Tilde, AttributeAction.Element],
        [CharCode.Circumflex, AttributeAction.Start],
        [CharCode.Dollar, AttributeAction.End],
        [CharCode.Asterisk, AttributeAction.Any],
        [CharCode.ExclamationMark, AttributeAction.Not],
        [CharCode.Pipe, AttributeAction.Hyphen]
      ]);
      unpackPseudos = /* @__PURE__ */ new Set([
        "has",
        "not",
        "matches",
        "is",
        "where",
        "host",
        "host-context"
      ]);
      pseudosToPseudoElements = /* @__PURE__ */ new Set([
        "before",
        "after",
        "first-line",
        "first-letter"
      ]);
      stripQuotesFromPseudos = /* @__PURE__ */ new Set(["contains", "icontains"]);
    }
  });

  // node_modules/.pnpm/css-what@8.1.0/node_modules/css-what/dist/stringify.js
  function stringify(selector) {
    let result = "";
    const stack = [{ selector, group: 0, index: 0 }];
    while (stack.length > 0) {
      const frame = stack[stack.length - 1];
      const tokens = frame.selector[frame.group];
      if (frame.group === frame.selector.length) {
        stack.pop();
        if (stack.length > 0) {
          result += ")";
        }
      } else if (frame.index === tokens.length) {
        frame.index = 0;
        if (++frame.group < frame.selector.length) {
          result += ", ";
        }
      } else {
        const token = tokens[frame.index];
        result += stringifyToken(token, frame.index, tokens);
        if (token.type === SelectorType.Pseudo && Array.isArray(token.data)) {
          stack.push({ selector: token.data, group: 0, index: 0 });
        }
        frame.index++;
      }
    }
    return result;
  }
  function stringifyToken(token, index, array) {
    switch (token.type) {
      // Simple types
      case SelectorType.Child: {
        return index === 0 ? "> " : " > ";
      }
      case SelectorType.Parent: {
        return index === 0 ? "< " : " < ";
      }
      case SelectorType.Sibling: {
        return index === 0 ? "~ " : " ~ ";
      }
      case SelectorType.Adjacent: {
        return index === 0 ? "+ " : " + ";
      }
      case SelectorType.Descendant: {
        return " ";
      }
      case SelectorType.ColumnCombinator: {
        return index === 0 ? "|| " : " || ";
      }
      case SelectorType.Universal: {
        return token.namespace === "*" && index + 1 < array.length && "name" in array[index + 1] ? "" : `${getNamespace(token.namespace)}*`;
      }
      case SelectorType.Tag: {
        return getNamespacedName(token);
      }
      case SelectorType.PseudoElement: {
        return `::${escapeName(token.name, charsToEscapeInName)}${token.data === null ? "" : `(${escapeName(token.data, charsToEscapeInPseudoValue)})`}`;
      }
      case SelectorType.Pseudo: {
        return `:${escapeName(token.name, charsToEscapeInName)}${token.data === null ? "" : typeof token.data === "string" ? `(${escapeName(token.data, charsToEscapeInPseudoValue, !pseudosWithNumericArguments.has(token.name))})` : "("}`;
      }
      case SelectorType.Attribute: {
        if (token.name === "id" && token.action === AttributeAction.Equals && token.ignoreCase === "quirks" && !token.namespace) {
          return `#${escapeName(token.value, charsToEscapeInName)}`;
        }
        if (token.name === "class" && token.action === AttributeAction.Element && token.ignoreCase === "quirks" && !token.namespace) {
          return `.${escapeName(token.value, charsToEscapeInName)}`;
        }
        const name = getNamespacedName(token);
        if (token.action === AttributeAction.Exists) {
          return `[${name}]`;
        }
        return `[${name}${getActionValue(token.action)}="${escapeName(token.value, charsToEscapeInAttributeValue)}"${token.ignoreCase === null ? "" : token.ignoreCase ? " i" : " s"}]`;
      }
    }
  }
  function getActionValue(action) {
    switch (action) {
      case AttributeAction.Equals: {
        return "";
      }
      case AttributeAction.Element: {
        return "~";
      }
      case AttributeAction.Start: {
        return "^";
      }
      case AttributeAction.End: {
        return "$";
      }
      case AttributeAction.Any: {
        return "*";
      }
      case AttributeAction.Not: {
        return "!";
      }
      case AttributeAction.Hyphen: {
        return "|";
      }
      default: {
        throw new Error("Shouldn't be here");
      }
    }
  }
  function getNamespacedName(token) {
    return `${getNamespace(token.namespace)}${escapeName(token.name, charsToEscapeInName)}`;
  }
  function getNamespace(namespace) {
    return namespace === null ? "" : `${namespace === "*" ? "*" : escapeName(namespace, charsToEscapeInName)}|`;
  }
  function escapeName(name, charsToEscape, shouldEscapeLeadingDigits = true) {
    let lastIndex = 0;
    let escapedName = "";
    for (let index = 0; index < name.length; index++) {
      const code = name.charCodeAt(index);
      const isDigit = code >= 48 && code <= 57;
      const isNeedsHex = code <= 31 || code === 127 || shouldEscapeLeadingDigits && (isDigit && (index === 0 || index === 1 && name.charCodeAt(0) === 45) || index === 0 && code === 45 && name.length === 1);
      const escaped = isNeedsHex ? `\\${code === 0 ? "fffd" : code.toString(16)} ` : charsToEscape.has(code) ? `\\${name.charAt(index)}` : void 0;
      if (escaped !== void 0) {
        escapedName += name.slice(lastIndex, index) + escaped;
        lastIndex = index + 1;
      }
    }
    return escapedName.length > 0 ? escapedName + name.slice(lastIndex) : name;
  }
  var attribValueChars, pseudoValueChars, charsToEscapeInAttributeValue, charsToEscapeInPseudoValue, charsToEscapeInName, pseudosWithNumericArguments;
  var init_stringify = __esm({
    "node_modules/.pnpm/css-what@8.1.0/node_modules/css-what/dist/stringify.js"() {
      init_types();
      attribValueChars = ["\\", '"'];
      pseudoValueChars = [...attribValueChars, "(", ")"];
      charsToEscapeInAttributeValue = new Set(attribValueChars.map((c) => c.charCodeAt(0)));
      charsToEscapeInPseudoValue = new Set(pseudoValueChars.map((c) => c.charCodeAt(0)));
      charsToEscapeInName = new Set([
        ...pseudoValueChars,
        "~",
        "^",
        "$",
        "*",
        "+",
        "!",
        "|",
        ":",
        "[",
        "]",
        " ",
        ".",
        "%",
        "'",
        "#",
        ">",
        "<",
        "/",
        ",",
        ";",
        "=",
        "&",
        "?",
        "@",
        "`",
        "{",
        "}"
      ].map((c) => c.charCodeAt(0)));
      pseudosWithNumericArguments = /* @__PURE__ */ new Set([
        "nth-child",
        "nth-last-child",
        "nth-of-type",
        "nth-last-of-type"
      ]);
    }
  });

  // node_modules/.pnpm/css-what@8.1.0/node_modules/css-what/dist/index.js
  var dist_exports = {};
  __export(dist_exports, {
    AttributeAction: () => AttributeAction,
    IgnoreCaseMode: () => IgnoreCaseMode,
    SelectorType: () => SelectorType,
    isTraversal: () => isTraversal,
    parse: () => parse,
    stringify: () => stringify
  });
  var init_dist = __esm({
    "node_modules/.pnpm/css-what@8.1.0/node_modules/css-what/dist/index.js"() {
      init_parse();
      init_stringify();
      init_types();
    }
  });

  // node_modules/.pnpm/css-select@5.2.2/node_modules/css-select/lib/sort.js
  var require_sort = __commonJS({
    "node_modules/.pnpm/css-select@5.2.2/node_modules/css-select/lib/sort.js"(exports) {
      "use strict";
      Object.defineProperty(exports, "__esModule", { value: true });
      exports.isTraversal = void 0;
      var css_what_1 = (init_dist(), __toCommonJS(dist_exports));
      var procedure = /* @__PURE__ */ new Map([
        [css_what_1.SelectorType.Universal, 50],
        [css_what_1.SelectorType.Tag, 30],
        [css_what_1.SelectorType.Attribute, 1],
        [css_what_1.SelectorType.Pseudo, 0]
      ]);
      function isTraversal2(token) {
        return !procedure.has(token.type);
      }
      exports.isTraversal = isTraversal2;
      var attributes = /* @__PURE__ */ new Map([
        [css_what_1.AttributeAction.Exists, 10],
        [css_what_1.AttributeAction.Equals, 8],
        [css_what_1.AttributeAction.Not, 7],
        [css_what_1.AttributeAction.Start, 6],
        [css_what_1.AttributeAction.End, 6],
        [css_what_1.AttributeAction.Any, 5]
      ]);
      function sortByProcedure(arr) {
        var procs = arr.map(getProcedure);
        for (var i = 1; i < arr.length; i++) {
          var procNew = procs[i];
          if (procNew < 0)
            continue;
          for (var j = i - 1; j >= 0 && procNew < procs[j]; j--) {
            var token = arr[j + 1];
            arr[j + 1] = arr[j];
            arr[j] = token;
            procs[j + 1] = procs[j];
            procs[j] = procNew;
          }
        }
      }
      exports.default = sortByProcedure;
      function getProcedure(token) {
        var _a, _b;
        var proc = (_a = procedure.get(token.type)) !== null && _a !== void 0 ? _a : -1;
        if (token.type === css_what_1.SelectorType.Attribute) {
          proc = (_b = attributes.get(token.action)) !== null && _b !== void 0 ? _b : 4;
          if (token.action === css_what_1.AttributeAction.Equals && token.name === "id") {
            proc = 9;
          }
          if (token.ignoreCase) {
            proc >>= 1;
          }
        } else if (token.type === css_what_1.SelectorType.Pseudo) {
          if (!token.data) {
            proc = 3;
          } else if (token.name === "has" || token.name === "contains") {
            proc = 0;
          } else if (Array.isArray(token.data)) {
            proc = Math.min.apply(Math, token.data.map(function(d) {
              return Math.min.apply(Math, d.map(getProcedure));
            }));
            if (proc < 0) {
              proc = 0;
            }
          } else {
            proc = 2;
          }
        }
        return proc;
      }
    }
  });

  // node_modules/.pnpm/css-select@5.2.2/node_modules/css-select/lib/attributes.js
  var require_attributes = __commonJS({
    "node_modules/.pnpm/css-select@5.2.2/node_modules/css-select/lib/attributes.js"(exports) {
      "use strict";
      var __importDefault = exports && exports.__importDefault || function(mod) {
        return mod && mod.__esModule ? mod : { "default": mod };
      };
      Object.defineProperty(exports, "__esModule", { value: true });
      exports.attributeRules = void 0;
      var boolbase_1 = __importDefault(require_boolbase());
      var reChars = /[-[\]{}()*+?.,\\^$|#\s]/g;
      function escapeRegex(value) {
        return value.replace(reChars, "\\$&");
      }
      var caseInsensitiveAttributes = /* @__PURE__ */ new Set([
        "accept",
        "accept-charset",
        "align",
        "alink",
        "axis",
        "bgcolor",
        "charset",
        "checked",
        "clear",
        "codetype",
        "color",
        "compact",
        "declare",
        "defer",
        "dir",
        "direction",
        "disabled",
        "enctype",
        "face",
        "frame",
        "hreflang",
        "http-equiv",
        "lang",
        "language",
        "link",
        "media",
        "method",
        "multiple",
        "nohref",
        "noresize",
        "noshade",
        "nowrap",
        "readonly",
        "rel",
        "rev",
        "rules",
        "scope",
        "scrolling",
        "selected",
        "shape",
        "target",
        "text",
        "type",
        "valign",
        "valuetype",
        "vlink"
      ]);
      function shouldIgnoreCase(selector, options) {
        return typeof selector.ignoreCase === "boolean" ? selector.ignoreCase : selector.ignoreCase === "quirks" ? !!options.quirksMode : !options.xmlMode && caseInsensitiveAttributes.has(selector.name);
      }
      exports.attributeRules = {
        equals: function(next, data, options) {
          var adapter = options.adapter;
          var name = data.name;
          var value = data.value;
          if (shouldIgnoreCase(data, options)) {
            value = value.toLowerCase();
            return function(elem) {
              var attr2 = adapter.getAttributeValue(elem, name);
              return attr2 != null && attr2.length === value.length && attr2.toLowerCase() === value && next(elem);
            };
          }
          return function(elem) {
            return adapter.getAttributeValue(elem, name) === value && next(elem);
          };
        },
        hyphen: function(next, data, options) {
          var adapter = options.adapter;
          var name = data.name;
          var value = data.value;
          var len = value.length;
          if (shouldIgnoreCase(data, options)) {
            value = value.toLowerCase();
            return function hyphenIC(elem) {
              var attr2 = adapter.getAttributeValue(elem, name);
              return attr2 != null && (attr2.length === len || attr2.charAt(len) === "-") && attr2.substr(0, len).toLowerCase() === value && next(elem);
            };
          }
          return function hyphen(elem) {
            var attr2 = adapter.getAttributeValue(elem, name);
            return attr2 != null && (attr2.length === len || attr2.charAt(len) === "-") && attr2.substr(0, len) === value && next(elem);
          };
        },
        element: function(next, data, options) {
          var adapter = options.adapter;
          var name = data.name, value = data.value;
          if (/\s/.test(value)) {
            return boolbase_1.default.falseFunc;
          }
          var regex = new RegExp("(?:^|\\s)".concat(escapeRegex(value), "(?:$|\\s)"), shouldIgnoreCase(data, options) ? "i" : "");
          return function element(elem) {
            var attr2 = adapter.getAttributeValue(elem, name);
            return attr2 != null && attr2.length >= value.length && regex.test(attr2) && next(elem);
          };
        },
        exists: function(next, _a, _b) {
          var name = _a.name;
          var adapter = _b.adapter;
          return function(elem) {
            return adapter.hasAttrib(elem, name) && next(elem);
          };
        },
        start: function(next, data, options) {
          var adapter = options.adapter;
          var name = data.name;
          var value = data.value;
          var len = value.length;
          if (len === 0) {
            return boolbase_1.default.falseFunc;
          }
          if (shouldIgnoreCase(data, options)) {
            value = value.toLowerCase();
            return function(elem) {
              var attr2 = adapter.getAttributeValue(elem, name);
              return attr2 != null && attr2.length >= len && attr2.substr(0, len).toLowerCase() === value && next(elem);
            };
          }
          return function(elem) {
            var _a;
            return !!((_a = adapter.getAttributeValue(elem, name)) === null || _a === void 0 ? void 0 : _a.startsWith(value)) && next(elem);
          };
        },
        end: function(next, data, options) {
          var adapter = options.adapter;
          var name = data.name;
          var value = data.value;
          var len = -value.length;
          if (len === 0) {
            return boolbase_1.default.falseFunc;
          }
          if (shouldIgnoreCase(data, options)) {
            value = value.toLowerCase();
            return function(elem) {
              var _a;
              return ((_a = adapter.getAttributeValue(elem, name)) === null || _a === void 0 ? void 0 : _a.substr(len).toLowerCase()) === value && next(elem);
            };
          }
          return function(elem) {
            var _a;
            return !!((_a = adapter.getAttributeValue(elem, name)) === null || _a === void 0 ? void 0 : _a.endsWith(value)) && next(elem);
          };
        },
        any: function(next, data, options) {
          var adapter = options.adapter;
          var name = data.name, value = data.value;
          if (value === "") {
            return boolbase_1.default.falseFunc;
          }
          if (shouldIgnoreCase(data, options)) {
            var regex_1 = new RegExp(escapeRegex(value), "i");
            return function anyIC(elem) {
              var attr2 = adapter.getAttributeValue(elem, name);
              return attr2 != null && attr2.length >= value.length && regex_1.test(attr2) && next(elem);
            };
          }
          return function(elem) {
            var _a;
            return !!((_a = adapter.getAttributeValue(elem, name)) === null || _a === void 0 ? void 0 : _a.includes(value)) && next(elem);
          };
        },
        not: function(next, data, options) {
          var adapter = options.adapter;
          var name = data.name;
          var value = data.value;
          if (value === "") {
            return function(elem) {
              return !!adapter.getAttributeValue(elem, name) && next(elem);
            };
          } else if (shouldIgnoreCase(data, options)) {
            value = value.toLowerCase();
            return function(elem) {
              var attr2 = adapter.getAttributeValue(elem, name);
              return (attr2 == null || attr2.length !== value.length || attr2.toLowerCase() !== value) && next(elem);
            };
          }
          return function(elem) {
            return adapter.getAttributeValue(elem, name) !== value && next(elem);
          };
        }
      };
    }
  });

  // node_modules/.pnpm/nth-check@2.1.1/node_modules/nth-check/lib/parse.js
  var require_parse = __commonJS({
    "node_modules/.pnpm/nth-check@2.1.1/node_modules/nth-check/lib/parse.js"(exports) {
      "use strict";
      Object.defineProperty(exports, "__esModule", { value: true });
      exports.parse = void 0;
      var whitespace = /* @__PURE__ */ new Set([9, 10, 12, 13, 32]);
      var ZERO = "0".charCodeAt(0);
      var NINE = "9".charCodeAt(0);
      function parse2(formula) {
        formula = formula.trim().toLowerCase();
        if (formula === "even") {
          return [2, 0];
        } else if (formula === "odd") {
          return [2, 1];
        }
        var idx = 0;
        var a = 0;
        var sign = readSign();
        var number = readNumber();
        if (idx < formula.length && formula.charAt(idx) === "n") {
          idx++;
          a = sign * (number !== null && number !== void 0 ? number : 1);
          skipWhitespace();
          if (idx < formula.length) {
            sign = readSign();
            skipWhitespace();
            number = readNumber();
          } else {
            sign = number = 0;
          }
        }
        if (number === null || idx < formula.length) {
          throw new Error("n-th rule couldn't be parsed ('".concat(formula, "')"));
        }
        return [a, sign * number];
        function readSign() {
          if (formula.charAt(idx) === "-") {
            idx++;
            return -1;
          }
          if (formula.charAt(idx) === "+") {
            idx++;
          }
          return 1;
        }
        function readNumber() {
          var start = idx;
          var value = 0;
          while (idx < formula.length && formula.charCodeAt(idx) >= ZERO && formula.charCodeAt(idx) <= NINE) {
            value = value * 10 + (formula.charCodeAt(idx) - ZERO);
            idx++;
          }
          return idx === start ? null : value;
        }
        function skipWhitespace() {
          while (idx < formula.length && whitespace.has(formula.charCodeAt(idx))) {
            idx++;
          }
        }
      }
      exports.parse = parse2;
    }
  });

  // node_modules/.pnpm/nth-check@2.1.1/node_modules/nth-check/lib/compile.js
  var require_compile = __commonJS({
    "node_modules/.pnpm/nth-check@2.1.1/node_modules/nth-check/lib/compile.js"(exports) {
      "use strict";
      var __importDefault = exports && exports.__importDefault || function(mod) {
        return mod && mod.__esModule ? mod : { "default": mod };
      };
      Object.defineProperty(exports, "__esModule", { value: true });
      exports.generate = exports.compile = void 0;
      var boolbase_1 = __importDefault(require_boolbase());
      function compile(parsed) {
        var a = parsed[0];
        var b = parsed[1] - 1;
        if (b < 0 && a <= 0)
          return boolbase_1.default.falseFunc;
        if (a === -1)
          return function(index) {
            return index <= b;
          };
        if (a === 0)
          return function(index) {
            return index === b;
          };
        if (a === 1)
          return b < 0 ? boolbase_1.default.trueFunc : function(index) {
            return index >= b;
          };
        var absA = Math.abs(a);
        var bMod = (b % absA + absA) % absA;
        return a > 1 ? function(index) {
          return index >= b && index % absA === bMod;
        } : function(index) {
          return index <= b && index % absA === bMod;
        };
      }
      exports.compile = compile;
      function generate(parsed) {
        var a = parsed[0];
        var b = parsed[1] - 1;
        var n = 0;
        if (a < 0) {
          var aPos_1 = -a;
          var minValue_1 = (b % aPos_1 + aPos_1) % aPos_1;
          return function() {
            var val = minValue_1 + aPos_1 * n++;
            return val > b ? null : val;
          };
        }
        if (a === 0)
          return b < 0 ? (
            // There are no result — always return `null`
            function() {
              return null;
            }
          ) : (
            // Return `b` exactly once
            function() {
              return n++ === 0 ? b : null;
            }
          );
        if (b < 0) {
          b += a * Math.ceil(-b / a);
        }
        return function() {
          return a * n++ + b;
        };
      }
      exports.generate = generate;
    }
  });

  // node_modules/.pnpm/nth-check@2.1.1/node_modules/nth-check/lib/index.js
  var require_lib6 = __commonJS({
    "node_modules/.pnpm/nth-check@2.1.1/node_modules/nth-check/lib/index.js"(exports) {
      "use strict";
      Object.defineProperty(exports, "__esModule", { value: true });
      exports.sequence = exports.generate = exports.compile = exports.parse = void 0;
      var parse_js_1 = require_parse();
      Object.defineProperty(exports, "parse", { enumerable: true, get: function() {
        return parse_js_1.parse;
      } });
      var compile_js_1 = require_compile();
      Object.defineProperty(exports, "compile", { enumerable: true, get: function() {
        return compile_js_1.compile;
      } });
      Object.defineProperty(exports, "generate", { enumerable: true, get: function() {
        return compile_js_1.generate;
      } });
      function nthCheck(formula) {
        return (0, compile_js_1.compile)((0, parse_js_1.parse)(formula));
      }
      exports.default = nthCheck;
      function sequence(formula) {
        return (0, compile_js_1.generate)((0, parse_js_1.parse)(formula));
      }
      exports.sequence = sequence;
    }
  });

  // node_modules/.pnpm/css-select@5.2.2/node_modules/css-select/lib/pseudo-selectors/filters.js
  var require_filters = __commonJS({
    "node_modules/.pnpm/css-select@5.2.2/node_modules/css-select/lib/pseudo-selectors/filters.js"(exports) {
      "use strict";
      var __importDefault = exports && exports.__importDefault || function(mod) {
        return mod && mod.__esModule ? mod : { "default": mod };
      };
      Object.defineProperty(exports, "__esModule", { value: true });
      exports.filters = void 0;
      var nth_check_1 = __importDefault(require_lib6());
      var boolbase_1 = __importDefault(require_boolbase());
      function getChildFunc(next, adapter) {
        return function(elem) {
          var parent = adapter.getParent(elem);
          return parent != null && adapter.isTag(parent) && next(elem);
        };
      }
      exports.filters = {
        contains: function(next, text7, _a) {
          var adapter = _a.adapter;
          return function contains(elem) {
            return next(elem) && adapter.getText(elem).includes(text7);
          };
        },
        icontains: function(next, text7, _a) {
          var adapter = _a.adapter;
          var itext = text7.toLowerCase();
          return function icontains(elem) {
            return next(elem) && adapter.getText(elem).toLowerCase().includes(itext);
          };
        },
        // Location specific methods
        "nth-child": function(next, rule, _a) {
          var adapter = _a.adapter, equals = _a.equals;
          var func = (0, nth_check_1.default)(rule);
          if (func === boolbase_1.default.falseFunc)
            return boolbase_1.default.falseFunc;
          if (func === boolbase_1.default.trueFunc)
            return getChildFunc(next, adapter);
          return function nthChild(elem) {
            var siblings = adapter.getSiblings(elem);
            var pos = 0;
            for (var i = 0; i < siblings.length; i++) {
              if (equals(elem, siblings[i]))
                break;
              if (adapter.isTag(siblings[i])) {
                pos++;
              }
            }
            return func(pos) && next(elem);
          };
        },
        "nth-last-child": function(next, rule, _a) {
          var adapter = _a.adapter, equals = _a.equals;
          var func = (0, nth_check_1.default)(rule);
          if (func === boolbase_1.default.falseFunc)
            return boolbase_1.default.falseFunc;
          if (func === boolbase_1.default.trueFunc)
            return getChildFunc(next, adapter);
          return function nthLastChild(elem) {
            var siblings = adapter.getSiblings(elem);
            var pos = 0;
            for (var i = siblings.length - 1; i >= 0; i--) {
              if (equals(elem, siblings[i]))
                break;
              if (adapter.isTag(siblings[i])) {
                pos++;
              }
            }
            return func(pos) && next(elem);
          };
        },
        "nth-of-type": function(next, rule, _a) {
          var adapter = _a.adapter, equals = _a.equals;
          var func = (0, nth_check_1.default)(rule);
          if (func === boolbase_1.default.falseFunc)
            return boolbase_1.default.falseFunc;
          if (func === boolbase_1.default.trueFunc)
            return getChildFunc(next, adapter);
          return function nthOfType(elem) {
            var siblings = adapter.getSiblings(elem);
            var pos = 0;
            for (var i = 0; i < siblings.length; i++) {
              var currentSibling = siblings[i];
              if (equals(elem, currentSibling))
                break;
              if (adapter.isTag(currentSibling) && adapter.getName(currentSibling) === adapter.getName(elem)) {
                pos++;
              }
            }
            return func(pos) && next(elem);
          };
        },
        "nth-last-of-type": function(next, rule, _a) {
          var adapter = _a.adapter, equals = _a.equals;
          var func = (0, nth_check_1.default)(rule);
          if (func === boolbase_1.default.falseFunc)
            return boolbase_1.default.falseFunc;
          if (func === boolbase_1.default.trueFunc)
            return getChildFunc(next, adapter);
          return function nthLastOfType(elem) {
            var siblings = adapter.getSiblings(elem);
            var pos = 0;
            for (var i = siblings.length - 1; i >= 0; i--) {
              var currentSibling = siblings[i];
              if (equals(elem, currentSibling))
                break;
              if (adapter.isTag(currentSibling) && adapter.getName(currentSibling) === adapter.getName(elem)) {
                pos++;
              }
            }
            return func(pos) && next(elem);
          };
        },
        // TODO determine the actual root element
        root: function(next, _rule, _a) {
          var adapter = _a.adapter;
          return function(elem) {
            var parent = adapter.getParent(elem);
            return (parent == null || !adapter.isTag(parent)) && next(elem);
          };
        },
        scope: function(next, rule, options, context) {
          var equals = options.equals;
          if (!context || context.length === 0) {
            return exports.filters["root"](next, rule, options);
          }
          if (context.length === 1) {
            return function(elem) {
              return equals(context[0], elem) && next(elem);
            };
          }
          return function(elem) {
            return context.includes(elem) && next(elem);
          };
        },
        hover: dynamicStatePseudo("isHovered"),
        visited: dynamicStatePseudo("isVisited"),
        active: dynamicStatePseudo("isActive")
      };
      function dynamicStatePseudo(name) {
        return function dynamicPseudo(next, _rule, _a) {
          var adapter = _a.adapter;
          var func = adapter[name];
          if (typeof func !== "function") {
            return boolbase_1.default.falseFunc;
          }
          return function active(elem) {
            return func(elem) && next(elem);
          };
        };
      }
    }
  });

  // node_modules/.pnpm/css-select@5.2.2/node_modules/css-select/lib/pseudo-selectors/pseudos.js
  var require_pseudos = __commonJS({
    "node_modules/.pnpm/css-select@5.2.2/node_modules/css-select/lib/pseudo-selectors/pseudos.js"(exports) {
      "use strict";
      Object.defineProperty(exports, "__esModule", { value: true });
      exports.verifyPseudoArgs = exports.pseudos = void 0;
      exports.pseudos = {
        empty: function(elem, _a) {
          var adapter = _a.adapter;
          return !adapter.getChildren(elem).some(function(elem2) {
            return adapter.isTag(elem2) || adapter.getText(elem2) !== "";
          });
        },
        "first-child": function(elem, _a) {
          var adapter = _a.adapter, equals = _a.equals;
          if (adapter.prevElementSibling) {
            return adapter.prevElementSibling(elem) == null;
          }
          var firstChild = adapter.getSiblings(elem).find(function(elem2) {
            return adapter.isTag(elem2);
          });
          return firstChild != null && equals(elem, firstChild);
        },
        "last-child": function(elem, _a) {
          var adapter = _a.adapter, equals = _a.equals;
          var siblings = adapter.getSiblings(elem);
          for (var i = siblings.length - 1; i >= 0; i--) {
            if (equals(elem, siblings[i]))
              return true;
            if (adapter.isTag(siblings[i]))
              break;
          }
          return false;
        },
        "first-of-type": function(elem, _a) {
          var adapter = _a.adapter, equals = _a.equals;
          var siblings = adapter.getSiblings(elem);
          var elemName = adapter.getName(elem);
          for (var i = 0; i < siblings.length; i++) {
            var currentSibling = siblings[i];
            if (equals(elem, currentSibling))
              return true;
            if (adapter.isTag(currentSibling) && adapter.getName(currentSibling) === elemName) {
              break;
            }
          }
          return false;
        },
        "last-of-type": function(elem, _a) {
          var adapter = _a.adapter, equals = _a.equals;
          var siblings = adapter.getSiblings(elem);
          var elemName = adapter.getName(elem);
          for (var i = siblings.length - 1; i >= 0; i--) {
            var currentSibling = siblings[i];
            if (equals(elem, currentSibling))
              return true;
            if (adapter.isTag(currentSibling) && adapter.getName(currentSibling) === elemName) {
              break;
            }
          }
          return false;
        },
        "only-of-type": function(elem, _a) {
          var adapter = _a.adapter, equals = _a.equals;
          var elemName = adapter.getName(elem);
          return adapter.getSiblings(elem).every(function(sibling) {
            return equals(elem, sibling) || !adapter.isTag(sibling) || adapter.getName(sibling) !== elemName;
          });
        },
        "only-child": function(elem, _a) {
          var adapter = _a.adapter, equals = _a.equals;
          return adapter.getSiblings(elem).every(function(sibling) {
            return equals(elem, sibling) || !adapter.isTag(sibling);
          });
        }
      };
      function verifyPseudoArgs(func, name, subselect, argIndex) {
        if (subselect === null) {
          if (func.length > argIndex) {
            throw new Error("Pseudo-class :".concat(name, " requires an argument"));
          }
        } else if (func.length === argIndex) {
          throw new Error("Pseudo-class :".concat(name, " doesn't have any arguments"));
        }
      }
      exports.verifyPseudoArgs = verifyPseudoArgs;
    }
  });

  // node_modules/.pnpm/css-select@5.2.2/node_modules/css-select/lib/pseudo-selectors/aliases.js
  var require_aliases = __commonJS({
    "node_modules/.pnpm/css-select@5.2.2/node_modules/css-select/lib/pseudo-selectors/aliases.js"(exports) {
      "use strict";
      Object.defineProperty(exports, "__esModule", { value: true });
      exports.aliases = void 0;
      exports.aliases = {
        // Links
        "any-link": ":is(a, area, link)[href]",
        link: ":any-link:not(:visited)",
        // Forms
        // https://html.spec.whatwg.org/multipage/scripting.html#disabled-elements
        disabled: ":is(\n        :is(button, input, select, textarea, optgroup, option)[disabled],\n        optgroup[disabled] > option,\n        fieldset[disabled]:not(fieldset[disabled] legend:first-of-type *)\n    )",
        enabled: ":not(:disabled)",
        checked: ":is(:is(input[type=radio], input[type=checkbox])[checked], option:selected)",
        required: ":is(input, select, textarea)[required]",
        optional: ":is(input, select, textarea):not([required])",
        // JQuery extensions
        // https://html.spec.whatwg.org/multipage/form-elements.html#concept-option-selectedness
        selected: "option:is([selected], select:not([multiple]):not(:has(> option[selected])) > :first-of-type)",
        checkbox: "[type=checkbox]",
        file: "[type=file]",
        password: "[type=password]",
        radio: "[type=radio]",
        reset: "[type=reset]",
        image: "[type=image]",
        submit: "[type=submit]",
        parent: ":not(:empty)",
        header: ":is(h1, h2, h3, h4, h5, h6)",
        button: ":is(button, input[type=button])",
        input: ":is(input, textarea, select, button)",
        text: "input:is(:not([type!='']), [type=text])"
      };
    }
  });

  // node_modules/.pnpm/css-select@5.2.2/node_modules/css-select/lib/pseudo-selectors/subselects.js
  var require_subselects = __commonJS({
    "node_modules/.pnpm/css-select@5.2.2/node_modules/css-select/lib/pseudo-selectors/subselects.js"(exports) {
      "use strict";
      var __spreadArray = exports && exports.__spreadArray || function(to, from, pack) {
        if (pack || arguments.length === 2) for (var i = 0, l = from.length, ar; i < l; i++) {
          if (ar || !(i in from)) {
            if (!ar) ar = Array.prototype.slice.call(from, 0, i);
            ar[i] = from[i];
          }
        }
        return to.concat(ar || Array.prototype.slice.call(from));
      };
      var __importDefault = exports && exports.__importDefault || function(mod) {
        return mod && mod.__esModule ? mod : { "default": mod };
      };
      Object.defineProperty(exports, "__esModule", { value: true });
      exports.subselects = exports.getNextSiblings = exports.ensureIsTag = exports.PLACEHOLDER_ELEMENT = void 0;
      var boolbase_1 = __importDefault(require_boolbase());
      var sort_js_1 = require_sort();
      exports.PLACEHOLDER_ELEMENT = {};
      function ensureIsTag(next, adapter) {
        if (next === boolbase_1.default.falseFunc)
          return boolbase_1.default.falseFunc;
        return function(elem) {
          return adapter.isTag(elem) && next(elem);
        };
      }
      exports.ensureIsTag = ensureIsTag;
      function getNextSiblings(elem, adapter) {
        var siblings = adapter.getSiblings(elem);
        if (siblings.length <= 1)
          return [];
        var elemIndex = siblings.indexOf(elem);
        if (elemIndex < 0 || elemIndex === siblings.length - 1)
          return [];
        return siblings.slice(elemIndex + 1).filter(adapter.isTag);
      }
      exports.getNextSiblings = getNextSiblings;
      function copyOptions(options) {
        return {
          xmlMode: !!options.xmlMode,
          lowerCaseAttributeNames: !!options.lowerCaseAttributeNames,
          lowerCaseTags: !!options.lowerCaseTags,
          quirksMode: !!options.quirksMode,
          cacheResults: !!options.cacheResults,
          pseudos: options.pseudos,
          adapter: options.adapter,
          equals: options.equals
        };
      }
      var is = function(next, token, options, context, compileToken) {
        var func = compileToken(token, copyOptions(options), context);
        return func === boolbase_1.default.trueFunc ? next : func === boolbase_1.default.falseFunc ? boolbase_1.default.falseFunc : function(elem) {
          return func(elem) && next(elem);
        };
      };
      exports.subselects = {
        is,
        /**
         * `:matches` and `:where` are aliases for `:is`.
         */
        matches: is,
        where: is,
        not: function(next, token, options, context, compileToken) {
          var func = compileToken(token, copyOptions(options), context);
          return func === boolbase_1.default.falseFunc ? next : func === boolbase_1.default.trueFunc ? boolbase_1.default.falseFunc : function(elem) {
            return !func(elem) && next(elem);
          };
        },
        has: function(next, subselect, options, _context, compileToken) {
          var adapter = options.adapter;
          var opts = copyOptions(options);
          opts.relativeSelector = true;
          var context = subselect.some(function(s) {
            return s.some(sort_js_1.isTraversal);
          }) ? (
            // Used as a placeholder. Will be replaced with the actual element.
            [exports.PLACEHOLDER_ELEMENT]
          ) : void 0;
          var compiled = compileToken(subselect, opts, context);
          if (compiled === boolbase_1.default.falseFunc)
            return boolbase_1.default.falseFunc;
          var hasElement = ensureIsTag(compiled, adapter);
          if (context && compiled !== boolbase_1.default.trueFunc) {
            var _a = compiled.shouldTestNextSiblings, shouldTestNextSiblings_1 = _a === void 0 ? false : _a;
            return function(elem) {
              if (!next(elem))
                return false;
              context[0] = elem;
              var childs = adapter.getChildren(elem);
              var nextElements = shouldTestNextSiblings_1 ? __spreadArray(__spreadArray([], childs, true), getNextSiblings(elem, adapter), true) : childs;
              return adapter.existsOne(hasElement, nextElements);
            };
          }
          return function(elem) {
            return next(elem) && adapter.existsOne(hasElement, adapter.getChildren(elem));
          };
        }
      };
    }
  });

  // node_modules/.pnpm/css-select@5.2.2/node_modules/css-select/lib/pseudo-selectors/index.js
  var require_pseudo_selectors = __commonJS({
    "node_modules/.pnpm/css-select@5.2.2/node_modules/css-select/lib/pseudo-selectors/index.js"(exports) {
      "use strict";
      Object.defineProperty(exports, "__esModule", { value: true });
      exports.compilePseudoSelector = exports.aliases = exports.pseudos = exports.filters = void 0;
      var css_what_1 = (init_dist(), __toCommonJS(dist_exports));
      var filters_js_1 = require_filters();
      Object.defineProperty(exports, "filters", { enumerable: true, get: function() {
        return filters_js_1.filters;
      } });
      var pseudos_js_1 = require_pseudos();
      Object.defineProperty(exports, "pseudos", { enumerable: true, get: function() {
        return pseudos_js_1.pseudos;
      } });
      var aliases_js_1 = require_aliases();
      Object.defineProperty(exports, "aliases", { enumerable: true, get: function() {
        return aliases_js_1.aliases;
      } });
      var subselects_js_1 = require_subselects();
      function compilePseudoSelector(next, selector, options, context, compileToken) {
        var _a;
        var name = selector.name, data = selector.data;
        if (Array.isArray(data)) {
          if (!(name in subselects_js_1.subselects)) {
            throw new Error("Unknown pseudo-class :".concat(name, "(").concat(data, ")"));
          }
          return subselects_js_1.subselects[name](next, data, options, context, compileToken);
        }
        var userPseudo = (_a = options.pseudos) === null || _a === void 0 ? void 0 : _a[name];
        var stringPseudo = typeof userPseudo === "string" ? userPseudo : aliases_js_1.aliases[name];
        if (typeof stringPseudo === "string") {
          if (data != null) {
            throw new Error("Pseudo ".concat(name, " doesn't have any arguments"));
          }
          var alias = (0, css_what_1.parse)(stringPseudo);
          return subselects_js_1.subselects["is"](next, alias, options, context, compileToken);
        }
        if (typeof userPseudo === "function") {
          (0, pseudos_js_1.verifyPseudoArgs)(userPseudo, name, data, 1);
          return function(elem) {
            return userPseudo(elem, data) && next(elem);
          };
        }
        if (name in filters_js_1.filters) {
          return filters_js_1.filters[name](next, data, options, context);
        }
        if (name in pseudos_js_1.pseudos) {
          var pseudo_1 = pseudos_js_1.pseudos[name];
          (0, pseudos_js_1.verifyPseudoArgs)(pseudo_1, name, data, 2);
          return function(elem) {
            return pseudo_1(elem, options, data) && next(elem);
          };
        }
        throw new Error("Unknown pseudo-class :".concat(name));
      }
      exports.compilePseudoSelector = compilePseudoSelector;
    }
  });

  // node_modules/.pnpm/css-select@5.2.2/node_modules/css-select/lib/general.js
  var require_general = __commonJS({
    "node_modules/.pnpm/css-select@5.2.2/node_modules/css-select/lib/general.js"(exports) {
      "use strict";
      Object.defineProperty(exports, "__esModule", { value: true });
      exports.compileGeneralSelector = void 0;
      var attributes_js_1 = require_attributes();
      var index_js_1 = require_pseudo_selectors();
      var css_what_1 = (init_dist(), __toCommonJS(dist_exports));
      function getElementParent(node, adapter) {
        var parent = adapter.getParent(node);
        if (parent && adapter.isTag(parent)) {
          return parent;
        }
        return null;
      }
      function compileGeneralSelector(next, selector, options, context, compileToken) {
        var adapter = options.adapter, equals = options.equals;
        switch (selector.type) {
          case css_what_1.SelectorType.PseudoElement: {
            throw new Error("Pseudo-elements are not supported by css-select");
          }
          case css_what_1.SelectorType.ColumnCombinator: {
            throw new Error("Column combinators are not yet supported by css-select");
          }
          case css_what_1.SelectorType.Attribute: {
            if (selector.namespace != null) {
              throw new Error("Namespaced attributes are not yet supported by css-select");
            }
            if (!options.xmlMode || options.lowerCaseAttributeNames) {
              selector.name = selector.name.toLowerCase();
            }
            return attributes_js_1.attributeRules[selector.action](next, selector, options);
          }
          case css_what_1.SelectorType.Pseudo: {
            return (0, index_js_1.compilePseudoSelector)(next, selector, options, context, compileToken);
          }
          // Tags
          case css_what_1.SelectorType.Tag: {
            if (selector.namespace != null) {
              throw new Error("Namespaced tag names are not yet supported by css-select");
            }
            var name_1 = selector.name;
            if (!options.xmlMode || options.lowerCaseTags) {
              name_1 = name_1.toLowerCase();
            }
            return function tag(elem) {
              return adapter.getName(elem) === name_1 && next(elem);
            };
          }
          // Traversal
          case css_what_1.SelectorType.Descendant: {
            if (options.cacheResults === false || typeof WeakSet === "undefined") {
              return function descendant(elem) {
                var current = elem;
                while (current = getElementParent(current, adapter)) {
                  if (next(current)) {
                    return true;
                  }
                }
                return false;
              };
            }
            var isFalseCache_1 = /* @__PURE__ */ new WeakSet();
            return function cachedDescendant(elem) {
              var current = elem;
              while (current = getElementParent(current, adapter)) {
                if (!isFalseCache_1.has(current)) {
                  if (adapter.isTag(current) && next(current)) {
                    return true;
                  }
                  isFalseCache_1.add(current);
                }
              }
              return false;
            };
          }
          case "_flexibleDescendant": {
            return function flexibleDescendant(elem) {
              var current = elem;
              do {
                if (next(current))
                  return true;
              } while (current = getElementParent(current, adapter));
              return false;
            };
          }
          case css_what_1.SelectorType.Parent: {
            return function parent(elem) {
              return adapter.getChildren(elem).some(function(elem2) {
                return adapter.isTag(elem2) && next(elem2);
              });
            };
          }
          case css_what_1.SelectorType.Child: {
            return function child(elem) {
              var parent = adapter.getParent(elem);
              return parent != null && adapter.isTag(parent) && next(parent);
            };
          }
          case css_what_1.SelectorType.Sibling: {
            return function sibling(elem) {
              var siblings = adapter.getSiblings(elem);
              for (var i = 0; i < siblings.length; i++) {
                var currentSibling = siblings[i];
                if (equals(elem, currentSibling))
                  break;
                if (adapter.isTag(currentSibling) && next(currentSibling)) {
                  return true;
                }
              }
              return false;
            };
          }
          case css_what_1.SelectorType.Adjacent: {
            if (adapter.prevElementSibling) {
              return function adjacent(elem) {
                var previous = adapter.prevElementSibling(elem);
                return previous != null && next(previous);
              };
            }
            return function adjacent(elem) {
              var siblings = adapter.getSiblings(elem);
              var lastElement;
              for (var i = 0; i < siblings.length; i++) {
                var currentSibling = siblings[i];
                if (equals(elem, currentSibling))
                  break;
                if (adapter.isTag(currentSibling)) {
                  lastElement = currentSibling;
                }
              }
              return !!lastElement && next(lastElement);
            };
          }
          case css_what_1.SelectorType.Universal: {
            if (selector.namespace != null && selector.namespace !== "*") {
              throw new Error("Namespaced universal selectors are not yet supported by css-select");
            }
            return next;
          }
        }
      }
      exports.compileGeneralSelector = compileGeneralSelector;
    }
  });

  // node_modules/.pnpm/css-select@5.2.2/node_modules/css-select/lib/compile.js
  var require_compile2 = __commonJS({
    "node_modules/.pnpm/css-select@5.2.2/node_modules/css-select/lib/compile.js"(exports) {
      "use strict";
      var __createBinding = exports && exports.__createBinding || (Object.create ? (function(o, m, k, k2) {
        if (k2 === void 0) k2 = k;
        var desc = Object.getOwnPropertyDescriptor(m, k);
        if (!desc || ("get" in desc ? !m.__esModule : desc.writable || desc.configurable)) {
          desc = { enumerable: true, get: function() {
            return m[k];
          } };
        }
        Object.defineProperty(o, k2, desc);
      }) : (function(o, m, k, k2) {
        if (k2 === void 0) k2 = k;
        o[k2] = m[k];
      }));
      var __setModuleDefault = exports && exports.__setModuleDefault || (Object.create ? (function(o, v) {
        Object.defineProperty(o, "default", { enumerable: true, value: v });
      }) : function(o, v) {
        o["default"] = v;
      });
      var __importStar = exports && exports.__importStar || function(mod) {
        if (mod && mod.__esModule) return mod;
        var result = {};
        if (mod != null) {
          for (var k in mod) if (k !== "default" && Object.prototype.hasOwnProperty.call(mod, k)) __createBinding(result, mod, k);
        }
        __setModuleDefault(result, mod);
        return result;
      };
      var __importDefault = exports && exports.__importDefault || function(mod) {
        return mod && mod.__esModule ? mod : { "default": mod };
      };
      Object.defineProperty(exports, "__esModule", { value: true });
      exports.compileToken = exports.compileUnsafe = exports.compile = void 0;
      var css_what_1 = (init_dist(), __toCommonJS(dist_exports));
      var boolbase_1 = __importDefault(require_boolbase());
      var sort_js_1 = __importStar(require_sort());
      var general_js_1 = require_general();
      var subselects_js_1 = require_subselects();
      function compile(selector, options, context) {
        var next = compileUnsafe(selector, options, context);
        return (0, subselects_js_1.ensureIsTag)(next, options.adapter);
      }
      exports.compile = compile;
      function compileUnsafe(selector, options, context) {
        var token = typeof selector === "string" ? (0, css_what_1.parse)(selector) : selector;
        return compileToken(token, options, context);
      }
      exports.compileUnsafe = compileUnsafe;
      function includesScopePseudo(t) {
        return t.type === css_what_1.SelectorType.Pseudo && (t.name === "scope" || Array.isArray(t.data) && t.data.some(function(data) {
          return data.some(includesScopePseudo);
        }));
      }
      var DESCENDANT_TOKEN = { type: css_what_1.SelectorType.Descendant };
      var FLEXIBLE_DESCENDANT_TOKEN = {
        type: "_flexibleDescendant"
      };
      var SCOPE_TOKEN = {
        type: css_what_1.SelectorType.Pseudo,
        name: "scope",
        data: null
      };
      function absolutize(token, _a, context) {
        var adapter = _a.adapter;
        var hasContext = !!(context === null || context === void 0 ? void 0 : context.every(function(e) {
          var parent = adapter.isTag(e) && adapter.getParent(e);
          return e === subselects_js_1.PLACEHOLDER_ELEMENT || parent && adapter.isTag(parent);
        }));
        for (var _i = 0, token_1 = token; _i < token_1.length; _i++) {
          var t = token_1[_i];
          if (t.length > 0 && (0, sort_js_1.isTraversal)(t[0]) && t[0].type !== css_what_1.SelectorType.Descendant) {
          } else if (hasContext && !t.some(includesScopePseudo)) {
            t.unshift(DESCENDANT_TOKEN);
          } else {
            continue;
          }
          t.unshift(SCOPE_TOKEN);
        }
      }
      function compileToken(token, options, context) {
        var _a;
        token.forEach(sort_js_1.default);
        context = (_a = options.context) !== null && _a !== void 0 ? _a : context;
        var isArrayContext = Array.isArray(context);
        var finalContext = context && (Array.isArray(context) ? context : [context]);
        if (options.relativeSelector !== false) {
          absolutize(token, options, finalContext);
        } else if (token.some(function(t) {
          return t.length > 0 && (0, sort_js_1.isTraversal)(t[0]);
        })) {
          throw new Error("Relative selectors are not allowed when the `relativeSelector` option is disabled");
        }
        var shouldTestNextSiblings = false;
        var query = token.map(function(rules) {
          if (rules.length >= 2) {
            var first = rules[0], second = rules[1];
            if (first.type !== css_what_1.SelectorType.Pseudo || first.name !== "scope") {
            } else if (isArrayContext && second.type === css_what_1.SelectorType.Descendant) {
              rules[1] = FLEXIBLE_DESCENDANT_TOKEN;
            } else if (second.type === css_what_1.SelectorType.Adjacent || second.type === css_what_1.SelectorType.Sibling) {
              shouldTestNextSiblings = true;
            }
          }
          return compileRules(rules, options, finalContext);
        }).reduce(reduceRules, boolbase_1.default.falseFunc);
        query.shouldTestNextSiblings = shouldTestNextSiblings;
        return query;
      }
      exports.compileToken = compileToken;
      function compileRules(rules, options, context) {
        var _a;
        return rules.reduce(function(previous, rule) {
          return previous === boolbase_1.default.falseFunc ? boolbase_1.default.falseFunc : (0, general_js_1.compileGeneralSelector)(previous, rule, options, context, compileToken);
        }, (_a = options.rootFunc) !== null && _a !== void 0 ? _a : boolbase_1.default.trueFunc);
      }
      function reduceRules(a, b) {
        if (b === boolbase_1.default.falseFunc || a === boolbase_1.default.trueFunc) {
          return a;
        }
        if (a === boolbase_1.default.falseFunc || b === boolbase_1.default.trueFunc) {
          return b;
        }
        return function combine(elem) {
          return a(elem) || b(elem);
        };
      }
    }
  });

  // node_modules/.pnpm/css-select@5.2.2/node_modules/css-select/lib/index.js
  var require_lib7 = __commonJS({
    "node_modules/.pnpm/css-select@5.2.2/node_modules/css-select/lib/index.js"(exports) {
      "use strict";
      var __createBinding = exports && exports.__createBinding || (Object.create ? (function(o, m, k, k2) {
        if (k2 === void 0) k2 = k;
        var desc = Object.getOwnPropertyDescriptor(m, k);
        if (!desc || ("get" in desc ? !m.__esModule : desc.writable || desc.configurable)) {
          desc = { enumerable: true, get: function() {
            return m[k];
          } };
        }
        Object.defineProperty(o, k2, desc);
      }) : (function(o, m, k, k2) {
        if (k2 === void 0) k2 = k;
        o[k2] = m[k];
      }));
      var __setModuleDefault = exports && exports.__setModuleDefault || (Object.create ? (function(o, v) {
        Object.defineProperty(o, "default", { enumerable: true, value: v });
      }) : function(o, v) {
        o["default"] = v;
      });
      var __importStar = exports && exports.__importStar || function(mod) {
        if (mod && mod.__esModule) return mod;
        var result = {};
        if (mod != null) {
          for (var k in mod) if (k !== "default" && Object.prototype.hasOwnProperty.call(mod, k)) __createBinding(result, mod, k);
        }
        __setModuleDefault(result, mod);
        return result;
      };
      var __importDefault = exports && exports.__importDefault || function(mod) {
        return mod && mod.__esModule ? mod : { "default": mod };
      };
      Object.defineProperty(exports, "__esModule", { value: true });
      exports.aliases = exports.pseudos = exports.filters = exports.is = exports.selectOne = exports.selectAll = exports.prepareContext = exports._compileToken = exports._compileUnsafe = exports.compile = void 0;
      var DomUtils = __importStar(require_lib5());
      var boolbase_1 = __importDefault(require_boolbase());
      var compile_js_1 = require_compile2();
      var subselects_js_1 = require_subselects();
      var defaultEquals = function(a, b) {
        return a === b;
      };
      var defaultOptions = {
        adapter: DomUtils,
        equals: defaultEquals
      };
      function convertOptionFormats(options) {
        var _a, _b, _c, _d;
        var opts = options !== null && options !== void 0 ? options : defaultOptions;
        (_a = opts.adapter) !== null && _a !== void 0 ? _a : opts.adapter = DomUtils;
        (_b = opts.equals) !== null && _b !== void 0 ? _b : opts.equals = (_d = (_c = opts.adapter) === null || _c === void 0 ? void 0 : _c.equals) !== null && _d !== void 0 ? _d : defaultEquals;
        return opts;
      }
      function wrapCompile(func) {
        return function addAdapter(selector, options, context) {
          var opts = convertOptionFormats(options);
          return func(selector, opts, context);
        };
      }
      exports.compile = wrapCompile(compile_js_1.compile);
      exports._compileUnsafe = wrapCompile(compile_js_1.compileUnsafe);
      exports._compileToken = wrapCompile(compile_js_1.compileToken);
      function getSelectorFunc(searchFunc) {
        return function select(query, elements, options) {
          var opts = convertOptionFormats(options);
          if (typeof query !== "function") {
            query = (0, compile_js_1.compileUnsafe)(query, opts, elements);
          }
          var filteredElements = prepareContext(elements, opts.adapter, query.shouldTestNextSiblings);
          return searchFunc(query, filteredElements, opts);
        };
      }
      function prepareContext(elems, adapter, shouldTestNextSiblings) {
        if (shouldTestNextSiblings === void 0) {
          shouldTestNextSiblings = false;
        }
        if (shouldTestNextSiblings) {
          elems = appendNextSiblings(elems, adapter);
        }
        return Array.isArray(elems) ? adapter.removeSubsets(elems) : adapter.getChildren(elems);
      }
      exports.prepareContext = prepareContext;
      function appendNextSiblings(elem, adapter) {
        var elems = Array.isArray(elem) ? elem.slice(0) : [elem];
        var elemsLength = elems.length;
        for (var i = 0; i < elemsLength; i++) {
          var nextSiblings = (0, subselects_js_1.getNextSiblings)(elems[i], adapter);
          elems.push.apply(elems, nextSiblings);
        }
        return elems;
      }
      exports.selectAll = getSelectorFunc(function(query, elems, options) {
        return query === boolbase_1.default.falseFunc || !elems || elems.length === 0 ? [] : options.adapter.findAll(query, elems);
      });
      exports.selectOne = getSelectorFunc(function(query, elems, options) {
        return query === boolbase_1.default.falseFunc || !elems || elems.length === 0 ? null : options.adapter.findOne(query, elems);
      });
      function is(elem, query, options) {
        var opts = convertOptionFormats(options);
        return (typeof query === "function" ? query : (0, compile_js_1.compile)(query, opts))(elem);
      }
      exports.is = is;
      exports.default = exports.selectAll;
      var index_js_1 = require_pseudo_selectors();
      Object.defineProperty(exports, "filters", { enumerable: true, get: function() {
        return index_js_1.filters;
      } });
      Object.defineProperty(exports, "pseudos", { enumerable: true, get: function() {
        return index_js_1.pseudos;
      } });
      Object.defineProperty(exports, "aliases", { enumerable: true, get: function() {
        return index_js_1.aliases;
      } });
    }
  });

  // node_modules/.pnpm/node-html-parser@6.1.13/node_modules/node-html-parser/dist/back.js
  var require_back = __commonJS({
    "node_modules/.pnpm/node-html-parser@6.1.13/node_modules/node-html-parser/dist/back.js"(exports) {
      "use strict";
      Object.defineProperty(exports, "__esModule", { value: true });
      function arr_back(arr) {
        return arr[arr.length - 1];
      }
      exports.default = arr_back;
    }
  });

  // node_modules/.pnpm/node-html-parser@6.1.13/node_modules/node-html-parser/dist/matcher.js
  var require_matcher = __commonJS({
    "node_modules/.pnpm/node-html-parser@6.1.13/node_modules/node-html-parser/dist/matcher.js"(exports) {
      "use strict";
      var __importDefault = exports && exports.__importDefault || function(mod) {
        return mod && mod.__esModule ? mod : { "default": mod };
      };
      Object.defineProperty(exports, "__esModule", { value: true });
      var type_1 = __importDefault(require_type());
      function isTag(node) {
        return node && node.nodeType === type_1.default.ELEMENT_NODE;
      }
      function getAttributeValue(elem, name) {
        return isTag(elem) ? elem.getAttribute(name) : void 0;
      }
      function getName(elem) {
        return (elem && elem.rawTagName || "").toLowerCase();
      }
      function getChildren(node) {
        return node && node.childNodes;
      }
      function getParent(node) {
        return node ? node.parentNode : null;
      }
      function getText(node) {
        return node.text;
      }
      function removeSubsets(nodes) {
        var idx = nodes.length;
        var node;
        var ancestor;
        var replace;
        while (--idx > -1) {
          node = ancestor = nodes[idx];
          nodes[idx] = null;
          replace = true;
          while (ancestor) {
            if (nodes.indexOf(ancestor) > -1) {
              replace = false;
              nodes.splice(idx, 1);
              break;
            }
            ancestor = getParent(ancestor);
          }
          if (replace) {
            nodes[idx] = node;
          }
        }
        return nodes;
      }
      function existsOne(test, elems) {
        return elems.some(function(elem) {
          return isTag(elem) ? test(elem) || existsOne(test, getChildren(elem)) : false;
        });
      }
      function getSiblings(node) {
        var parent = getParent(node);
        return parent ? getChildren(parent) : [];
      }
      function hasAttrib(elem, name) {
        return getAttributeValue(elem, name) !== void 0;
      }
      function findOne(test, elems) {
        var elem = null;
        for (var i = 0, l = elems === null || elems === void 0 ? void 0 : elems.length; i < l && !elem; i++) {
          var el = elems[i];
          if (test(el)) {
            elem = el;
          } else {
            var childs = getChildren(el);
            if (childs && childs.length > 0) {
              elem = findOne(test, childs);
            }
          }
        }
        return elem;
      }
      function findAll(test, nodes) {
        var result = [];
        for (var i = 0, j = nodes.length; i < j; i++) {
          if (!isTag(nodes[i]))
            continue;
          if (test(nodes[i]))
            result.push(nodes[i]);
          var childs = getChildren(nodes[i]);
          if (childs)
            result = result.concat(findAll(test, childs));
        }
        return result;
      }
      exports.default = {
        isTag,
        getAttributeValue,
        getName,
        getChildren,
        getParent,
        getText,
        removeSubsets,
        existsOne,
        getSiblings,
        hasAttrib,
        findOne,
        findAll
      };
    }
  });

  // node_modules/.pnpm/node-html-parser@6.1.13/node_modules/node-html-parser/dist/void-tag.js
  var require_void_tag = __commonJS({
    "node_modules/.pnpm/node-html-parser@6.1.13/node_modules/node-html-parser/dist/void-tag.js"(exports) {
      "use strict";
      Object.defineProperty(exports, "__esModule", { value: true });
      var VoidTag = (
        /** @class */
        (function() {
          function VoidTag2(addClosingSlash, tags) {
            if (addClosingSlash === void 0) {
              addClosingSlash = false;
            }
            this.addClosingSlash = addClosingSlash;
            if (Array.isArray(tags)) {
              this.voidTags = tags.reduce(function(set, tag) {
                return set.add(tag.toLowerCase()).add(tag.toUpperCase()).add(tag);
              }, /* @__PURE__ */ new Set());
            } else {
              this.voidTags = ["area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param", "source", "track", "wbr"].reduce(function(set, tag) {
                return set.add(tag.toLowerCase()).add(tag.toUpperCase()).add(tag);
              }, /* @__PURE__ */ new Set());
            }
          }
          VoidTag2.prototype.formatNode = function(tag, attrs, innerHTML) {
            var addClosingSlash = this.addClosingSlash;
            var closingSpace = addClosingSlash && attrs && !attrs.endsWith(" ") ? " " : "";
            var closingSlash = addClosingSlash ? "".concat(closingSpace, "/") : "";
            return this.isVoidElement(tag.toLowerCase()) ? "<".concat(tag).concat(attrs).concat(closingSlash, ">") : "<".concat(tag).concat(attrs, ">").concat(innerHTML, "</").concat(tag, ">");
          };
          VoidTag2.prototype.isVoidElement = function(tag) {
            return this.voidTags.has(tag);
          };
          return VoidTag2;
        })()
      );
      exports.default = VoidTag;
    }
  });

  // node_modules/.pnpm/node-html-parser@6.1.13/node_modules/node-html-parser/dist/nodes/text.js
  var require_text = __commonJS({
    "node_modules/.pnpm/node-html-parser@6.1.13/node_modules/node-html-parser/dist/nodes/text.js"(exports) {
      "use strict";
      var __extends = exports && exports.__extends || /* @__PURE__ */ (function() {
        var extendStatics = function(d, b) {
          extendStatics = Object.setPrototypeOf || { __proto__: [] } instanceof Array && function(d2, b2) {
            d2.__proto__ = b2;
          } || function(d2, b2) {
            for (var p in b2) if (Object.prototype.hasOwnProperty.call(b2, p)) d2[p] = b2[p];
          };
          return extendStatics(d, b);
        };
        return function(d, b) {
          if (typeof b !== "function" && b !== null)
            throw new TypeError("Class extends value " + String(b) + " is not a constructor or null");
          extendStatics(d, b);
          function __() {
            this.constructor = d;
          }
          d.prototype = b === null ? Object.create(b) : (__.prototype = b.prototype, new __());
        };
      })();
      var __importDefault = exports && exports.__importDefault || function(mod) {
        return mod && mod.__esModule ? mod : { "default": mod };
      };
      Object.defineProperty(exports, "__esModule", { value: true });
      var he_1 = require_he();
      var node_1 = __importDefault(require_node());
      var type_1 = __importDefault(require_type());
      var TextNode = (
        /** @class */
        (function(_super) {
          __extends(TextNode2, _super);
          function TextNode2(rawText, parentNode, range) {
            if (parentNode === void 0) {
              parentNode = null;
            }
            var _this = _super.call(this, parentNode, range) || this;
            _this.nodeType = type_1.default.TEXT_NODE;
            _this.rawTagName = "";
            _this._rawText = rawText;
            return _this;
          }
          TextNode2.prototype.clone = function() {
            return new TextNode2(this._rawText, null);
          };
          Object.defineProperty(TextNode2.prototype, "rawText", {
            get: function() {
              return this._rawText;
            },
            /**
             * Set rawText and invalidate trimmed caches
             */
            set: function(text7) {
              this._rawText = text7;
              this._trimmedRawText = void 0;
              this._trimmedText = void 0;
            },
            enumerable: false,
            configurable: true
          });
          Object.defineProperty(TextNode2.prototype, "trimmedRawText", {
            /**
             * Returns raw text with all whitespace trimmed except single leading/trailing non-breaking space
             */
            get: function() {
              if (this._trimmedRawText !== void 0)
                return this._trimmedRawText;
              this._trimmedRawText = trimText(this.rawText);
              return this._trimmedRawText;
            },
            enumerable: false,
            configurable: true
          });
          Object.defineProperty(TextNode2.prototype, "trimmedText", {
            /**
             * Returns text with all whitespace trimmed except single leading/trailing non-breaking space
             */
            get: function() {
              if (this._trimmedText !== void 0)
                return this._trimmedText;
              this._trimmedText = trimText(this.text);
              return this._trimmedText;
            },
            enumerable: false,
            configurable: true
          });
          Object.defineProperty(TextNode2.prototype, "text", {
            /**
             * Get unescaped text value of current node and its children.
             * @return {string} text content
             */
            get: function() {
              return (0, he_1.decode)(this.rawText);
            },
            enumerable: false,
            configurable: true
          });
          Object.defineProperty(TextNode2.prototype, "isWhitespace", {
            /**
             * Detect if the node contains only white space.
             * @return {boolean}
             */
            get: function() {
              return /^(\s|&nbsp;)*$/.test(this.rawText);
            },
            enumerable: false,
            configurable: true
          });
          TextNode2.prototype.toString = function() {
            return this.rawText;
          };
          return TextNode2;
        })(node_1.default)
      );
      exports.default = TextNode;
      function trimText(text7) {
        var i = 0;
        var startPos;
        var endPos;
        while (i >= 0 && i < text7.length) {
          if (/\S/.test(text7[i])) {
            if (startPos === void 0) {
              startPos = i;
              i = text7.length;
            } else {
              endPos = i;
              i = void 0;
            }
          }
          if (startPos === void 0)
            i++;
          else
            i--;
        }
        if (startPos === void 0)
          startPos = 0;
        if (endPos === void 0)
          endPos = text7.length - 1;
        var hasLeadingSpace = startPos > 0 && /[^\S\r\n]/.test(text7[startPos - 1]);
        var hasTrailingSpace = endPos < text7.length - 1 && /[^\S\r\n]/.test(text7[endPos + 1]);
        return (hasLeadingSpace ? " " : "") + text7.slice(startPos, endPos + 1) + (hasTrailingSpace ? " " : "");
      }
    }
  });

  // node_modules/.pnpm/node-html-parser@6.1.13/node_modules/node-html-parser/dist/nodes/html.js
  var require_html = __commonJS({
    "node_modules/.pnpm/node-html-parser@6.1.13/node_modules/node-html-parser/dist/nodes/html.js"(exports) {
      "use strict";
      var __extends = exports && exports.__extends || /* @__PURE__ */ (function() {
        var extendStatics = function(d, b) {
          extendStatics = Object.setPrototypeOf || { __proto__: [] } instanceof Array && function(d2, b2) {
            d2.__proto__ = b2;
          } || function(d2, b2) {
            for (var p in b2) if (Object.prototype.hasOwnProperty.call(b2, p)) d2[p] = b2[p];
          };
          return extendStatics(d, b);
        };
        return function(d, b) {
          if (typeof b !== "function" && b !== null)
            throw new TypeError("Class extends value " + String(b) + " is not a constructor or null");
          extendStatics(d, b);
          function __() {
            this.constructor = d;
          }
          d.prototype = b === null ? Object.create(b) : (__.prototype = b.prototype, new __());
        };
      })();
      var __assign = exports && exports.__assign || function() {
        __assign = Object.assign || function(t) {
          for (var s, i = 1, n = arguments.length; i < n; i++) {
            s = arguments[i];
            for (var p in s) if (Object.prototype.hasOwnProperty.call(s, p))
              t[p] = s[p];
          }
          return t;
        };
        return __assign.apply(this, arguments);
      };
      var __spreadArray = exports && exports.__spreadArray || function(to, from, pack) {
        if (pack || arguments.length === 2) for (var i = 0, l = from.length, ar; i < l; i++) {
          if (ar || !(i in from)) {
            if (!ar) ar = Array.prototype.slice.call(from, 0, i);
            ar[i] = from[i];
          }
        }
        return to.concat(ar || Array.prototype.slice.call(from));
      };
      var __importDefault = exports && exports.__importDefault || function(mod) {
        return mod && mod.__esModule ? mod : { "default": mod };
      };
      Object.defineProperty(exports, "__esModule", { value: true });
      exports.parse = exports.base_parse = void 0;
      var css_select_1 = require_lib7();
      var he_1 = __importDefault(require_he());
      var back_1 = __importDefault(require_back());
      var matcher_1 = __importDefault(require_matcher());
      var void_tag_1 = __importDefault(require_void_tag());
      var comment_1 = __importDefault(require_comment());
      var node_1 = __importDefault(require_node());
      var text_1 = __importDefault(require_text());
      var type_1 = __importDefault(require_type());
      function decode(val) {
        return JSON.parse(JSON.stringify(he_1.default.decode(val)));
      }
      var Htags = ["h1", "h2", "h3", "h4", "h5", "h6", "header", "hgroup"];
      var Dtags = ["details", "dialog", "dd", "div", "dt"];
      var Ftags = ["fieldset", "figcaption", "figure", "footer", "form"];
      var tableTags = ["table", "td", "tr"];
      var htmlTags = ["address", "article", "aside", "blockquote", "br", "hr", "li", "main", "nav", "ol", "p", "pre", "section", "ul"];
      var kBlockElements = /* @__PURE__ */ new Set();
      function addToKBlockElement() {
        var args = [];
        for (var _i = 0; _i < arguments.length; _i++) {
          args[_i] = arguments[_i];
        }
        var addToSet = function(array) {
          for (var index = 0; index < array.length; index++) {
            var element = array[index];
            kBlockElements.add(element);
            kBlockElements.add(element.toUpperCase());
          }
        };
        for (var _a = 0, args_1 = args; _a < args_1.length; _a++) {
          var arg = args_1[_a];
          addToSet(arg);
        }
      }
      addToKBlockElement(Htags, Dtags, Ftags, tableTags, htmlTags);
      var DOMTokenList = (
        /** @class */
        (function() {
          function DOMTokenList2(valuesInit, afterUpdate) {
            if (valuesInit === void 0) {
              valuesInit = [];
            }
            if (afterUpdate === void 0) {
              afterUpdate = function() {
                return null;
              };
            }
            this._set = new Set(valuesInit);
            this._afterUpdate = afterUpdate;
          }
          DOMTokenList2.prototype._validate = function(c) {
            if (/\s/.test(c)) {
              throw new Error("DOMException in DOMTokenList.add: The token '".concat(c, "' contains HTML space characters, which are not valid in tokens."));
            }
          };
          DOMTokenList2.prototype.add = function(c) {
            this._validate(c);
            this._set.add(c);
            this._afterUpdate(this);
          };
          DOMTokenList2.prototype.replace = function(c1, c2) {
            this._validate(c2);
            this._set.delete(c1);
            this._set.add(c2);
            this._afterUpdate(this);
          };
          DOMTokenList2.prototype.remove = function(c) {
            this._set.delete(c) && this._afterUpdate(this);
          };
          DOMTokenList2.prototype.toggle = function(c) {
            this._validate(c);
            if (this._set.has(c))
              this._set.delete(c);
            else
              this._set.add(c);
            this._afterUpdate(this);
          };
          DOMTokenList2.prototype.contains = function(c) {
            return this._set.has(c);
          };
          Object.defineProperty(DOMTokenList2.prototype, "length", {
            get: function() {
              return this._set.size;
            },
            enumerable: false,
            configurable: true
          });
          DOMTokenList2.prototype.values = function() {
            return this._set.values();
          };
          Object.defineProperty(DOMTokenList2.prototype, "value", {
            get: function() {
              return Array.from(this._set.values());
            },
            enumerable: false,
            configurable: true
          });
          DOMTokenList2.prototype.toString = function() {
            return Array.from(this._set.values()).join(" ");
          };
          return DOMTokenList2;
        })()
      );
      var HTMLElement = (
        /** @class */
        (function(_super) {
          __extends(HTMLElement2, _super);
          function HTMLElement2(tagName, keyAttrs, rawAttrs, parentNode, range, voidTag, _parseOptions) {
            if (rawAttrs === void 0) {
              rawAttrs = "";
            }
            if (parentNode === void 0) {
              parentNode = null;
            }
            if (voidTag === void 0) {
              voidTag = new void_tag_1.default();
            }
            if (_parseOptions === void 0) {
              _parseOptions = {};
            }
            var _this = _super.call(this, parentNode, range) || this;
            _this.rawAttrs = rawAttrs;
            _this.voidTag = voidTag;
            _this.nodeType = type_1.default.ELEMENT_NODE;
            _this.rawTagName = tagName;
            _this.rawAttrs = rawAttrs || "";
            _this.id = keyAttrs.id || "";
            _this.childNodes = [];
            _this._parseOptions = _parseOptions;
            _this.classList = new DOMTokenList(
              keyAttrs.class ? keyAttrs.class.split(/\s+/) : [],
              function(classList) {
                return _this.setAttribute("class", classList.toString());
              }
              // eslint-disable-line @typescript-eslint/no-unsafe-member-access, @typescript-eslint/no-unsafe-call
            );
            if (keyAttrs.id) {
              if (!rawAttrs) {
                _this.rawAttrs = 'id="'.concat(keyAttrs.id, '"');
              }
            }
            if (keyAttrs.class) {
              if (!rawAttrs) {
                var cls = 'class="'.concat(_this.classList.toString(), '"');
                if (_this.rawAttrs) {
                  _this.rawAttrs += " ".concat(cls);
                } else {
                  _this.rawAttrs = cls;
                }
              }
            }
            return _this;
          }
          HTMLElement2.prototype.quoteAttribute = function(attr2) {
            if (attr2 == null) {
              return "null";
            }
            return JSON.stringify(attr2.replace(/"/g, "&quot;")).replace(/\\t/g, "	").replace(/\\n/g, "\n").replace(/\\r/g, "\r").replace(/\\/g, "");
          };
          HTMLElement2.prototype.removeChild = function(node) {
            this.childNodes = this.childNodes.filter(function(child) {
              return child !== node;
            });
            return this;
          };
          HTMLElement2.prototype.exchangeChild = function(oldNode, newNode) {
            var children2 = this.childNodes;
            this.childNodes = children2.map(function(child) {
              if (child === oldNode) {
                return newNode;
              }
              return child;
            });
            return this;
          };
          Object.defineProperty(HTMLElement2.prototype, "tagName", {
            get: function() {
              return this.rawTagName ? this.rawTagName.toUpperCase() : this.rawTagName;
            },
            set: function(newname) {
              this.rawTagName = newname.toLowerCase();
            },
            enumerable: false,
            configurable: true
          });
          Object.defineProperty(HTMLElement2.prototype, "localName", {
            get: function() {
              return this.rawTagName.toLowerCase();
            },
            enumerable: false,
            configurable: true
          });
          Object.defineProperty(HTMLElement2.prototype, "isVoidElement", {
            get: function() {
              return this.voidTag.isVoidElement(this.localName);
            },
            enumerable: false,
            configurable: true
          });
          Object.defineProperty(HTMLElement2.prototype, "rawText", {
            /**
             * Get escpaed (as-it) text value of current node and its children.
             * @return {string} text content
             */
            get: function() {
              if (/^br$/i.test(this.rawTagName)) {
                return "\n";
              }
              return this.childNodes.reduce(function(pre, cur) {
                return pre += cur.rawText;
              }, "");
            },
            enumerable: false,
            configurable: true
          });
          Object.defineProperty(HTMLElement2.prototype, "textContent", {
            get: function() {
              return decode(this.rawText);
            },
            set: function(val) {
              var content = [new text_1.default(val, this)];
              this.childNodes = content;
            },
            enumerable: false,
            configurable: true
          });
          Object.defineProperty(HTMLElement2.prototype, "text", {
            /**
             * Get unescaped text value of current node and its children.
             * @return {string} text content
             */
            get: function() {
              return decode(this.rawText);
            },
            enumerable: false,
            configurable: true
          });
          Object.defineProperty(HTMLElement2.prototype, "structuredText", {
            /**
             * Get structured Text (with '\n' etc.)
             * @return {string} structured text
             */
            get: function() {
              var currentBlock = [];
              var blocks2 = [currentBlock];
              function dfs(node) {
                if (node.nodeType === type_1.default.ELEMENT_NODE) {
                  if (kBlockElements.has(node.rawTagName)) {
                    if (currentBlock.length > 0) {
                      blocks2.push(currentBlock = []);
                    }
                    node.childNodes.forEach(dfs);
                    if (currentBlock.length > 0) {
                      blocks2.push(currentBlock = []);
                    }
                  } else {
                    node.childNodes.forEach(dfs);
                  }
                } else if (node.nodeType === type_1.default.TEXT_NODE) {
                  if (node.isWhitespace) {
                    currentBlock.prependWhitespace = true;
                  } else {
                    var text7 = node.trimmedText;
                    if (currentBlock.prependWhitespace) {
                      text7 = " ".concat(text7);
                      currentBlock.prependWhitespace = false;
                    }
                    currentBlock.push(text7);
                  }
                }
              }
              dfs(this);
              return blocks2.map(function(block2) {
                return block2.join("").replace(/\s{2,}/g, " ");
              }).join("\n").replace(/\s+$/, "");
            },
            enumerable: false,
            configurable: true
          });
          HTMLElement2.prototype.toString = function() {
            var tag = this.rawTagName;
            if (tag) {
              var attrs = this.rawAttrs ? " ".concat(this.rawAttrs) : "";
              return this.voidTag.formatNode(tag, attrs, this.innerHTML);
            }
            return this.innerHTML;
          };
          Object.defineProperty(HTMLElement2.prototype, "innerHTML", {
            get: function() {
              return this.childNodes.map(function(child) {
                return child.toString();
              }).join("");
            },
            set: function(content) {
              var r = parse2(content, this._parseOptions);
              var nodes = r.childNodes.length ? r.childNodes : [new text_1.default(content, this)];
              resetParent(nodes, this);
              resetParent(this.childNodes, null);
              this.childNodes = nodes;
            },
            enumerable: false,
            configurable: true
          });
          HTMLElement2.prototype.set_content = function(content, options) {
            if (options === void 0) {
              options = {};
            }
            if (content instanceof node_1.default) {
              content = [content];
            } else if (typeof content == "string") {
              options = __assign(__assign({}, this._parseOptions), options);
              var r = parse2(content, options);
              content = r.childNodes.length ? r.childNodes : [new text_1.default(r.innerHTML, this)];
            }
            resetParent(this.childNodes, null);
            resetParent(content, this);
            this.childNodes = content;
            return this;
          };
          HTMLElement2.prototype.replaceWith = function() {
            var _this = this;
            var nodes = [];
            for (var _i = 0; _i < arguments.length; _i++) {
              nodes[_i] = arguments[_i];
            }
            var parent = this.parentNode;
            var content = nodes.map(function(node) {
              if (node instanceof node_1.default) {
                return [node];
              } else if (typeof node == "string") {
                var r = parse2(node, _this._parseOptions);
                return r.childNodes.length ? r.childNodes : [new text_1.default(node, _this)];
              }
              return [];
            }).flat();
            var idx = parent.childNodes.findIndex(function(child) {
              return child === _this;
            });
            resetParent([this], null);
            parent.childNodes = __spreadArray(__spreadArray(__spreadArray([], parent.childNodes.slice(0, idx), true), resetParent(content, parent), true), parent.childNodes.slice(idx + 1), true);
            return this;
          };
          Object.defineProperty(HTMLElement2.prototype, "outerHTML", {
            get: function() {
              return this.toString();
            },
            enumerable: false,
            configurable: true
          });
          HTMLElement2.prototype.trimRight = function(pattern) {
            for (var i = 0; i < this.childNodes.length; i++) {
              var childNode = this.childNodes[i];
              if (childNode.nodeType === type_1.default.ELEMENT_NODE) {
                childNode.trimRight(pattern);
              } else {
                var index = childNode.rawText.search(pattern);
                if (index > -1) {
                  childNode.rawText = childNode.rawText.substr(0, index);
                  this.childNodes.length = i + 1;
                }
              }
            }
            return this;
          };
          Object.defineProperty(HTMLElement2.prototype, "structure", {
            /**
             * Get DOM structure
             * @return {string} structure
             */
            get: function() {
              var res = [];
              var indention = 0;
              function write(str) {
                res.push("  ".repeat(indention) + str);
              }
              function dfs(node) {
                var idStr = node.id ? "#".concat(node.id) : "";
                var classStr = node.classList.length ? ".".concat(node.classList.value.join(".")) : "";
                write("".concat(node.rawTagName).concat(idStr).concat(classStr));
                indention++;
                node.childNodes.forEach(function(childNode) {
                  if (childNode.nodeType === type_1.default.ELEMENT_NODE) {
                    dfs(childNode);
                  } else if (childNode.nodeType === type_1.default.TEXT_NODE) {
                    if (!childNode.isWhitespace) {
                      write("#text");
                    }
                  }
                });
                indention--;
              }
              dfs(this);
              return res.join("\n");
            },
            enumerable: false,
            configurable: true
          });
          HTMLElement2.prototype.removeWhitespace = function() {
            var _this = this;
            var o = 0;
            this.childNodes.forEach(function(node) {
              if (node.nodeType === type_1.default.TEXT_NODE) {
                if (node.isWhitespace) {
                  return;
                }
                node.rawText = node.trimmedRawText;
              } else if (node.nodeType === type_1.default.ELEMENT_NODE) {
                node.removeWhitespace();
              }
              _this.childNodes[o++] = node;
            });
            this.childNodes.length = o;
            return this;
          };
          HTMLElement2.prototype.querySelectorAll = function(selector) {
            return (0, css_select_1.selectAll)(selector, this, {
              xmlMode: true,
              adapter: matcher_1.default
            });
          };
          HTMLElement2.prototype.querySelector = function(selector) {
            return (0, css_select_1.selectOne)(selector, this, {
              xmlMode: true,
              adapter: matcher_1.default
            });
          };
          HTMLElement2.prototype.getElementsByTagName = function(tagName) {
            var upperCasedTagName = tagName.toUpperCase();
            var re = [];
            var stack = [];
            var currentNodeReference = this;
            var index = 0;
            while (index !== void 0) {
              var child = void 0;
              do {
                child = currentNodeReference.childNodes[index++];
              } while (index < currentNodeReference.childNodes.length && child === void 0);
              if (child === void 0) {
                currentNodeReference = currentNodeReference.parentNode;
                index = stack.pop();
                continue;
              }
              if (child.nodeType === type_1.default.ELEMENT_NODE) {
                if (tagName === "*" || child.tagName === upperCasedTagName)
                  re.push(child);
                if (child.childNodes.length > 0) {
                  stack.push(index);
                  currentNodeReference = child;
                  index = 0;
                }
              }
            }
            return re;
          };
          HTMLElement2.prototype.getElementById = function(id) {
            var stack = [];
            var currentNodeReference = this;
            var index = 0;
            while (index !== void 0) {
              var child = void 0;
              do {
                child = currentNodeReference.childNodes[index++];
              } while (index < currentNodeReference.childNodes.length && child === void 0);
              if (child === void 0) {
                currentNodeReference = currentNodeReference.parentNode;
                index = stack.pop();
                continue;
              }
              if (child.nodeType === type_1.default.ELEMENT_NODE) {
                if (child.id === id) {
                  return child;
                }
                ;
                if (child.childNodes.length > 0) {
                  stack.push(index);
                  currentNodeReference = child;
                  index = 0;
                }
              }
            }
            return null;
          };
          HTMLElement2.prototype.closest = function(selector) {
            var mapChild = /* @__PURE__ */ new Map();
            var el = this;
            var old = null;
            function findOne(test, elems) {
              var elem = null;
              for (var i = 0, l = elems.length; i < l && !elem; i++) {
                var el_1 = elems[i];
                if (test(el_1)) {
                  elem = el_1;
                } else {
                  var child = mapChild.get(el_1);
                  if (child) {
                    elem = findOne(test, [child]);
                  }
                }
              }
              return elem;
            }
            while (el) {
              mapChild.set(el, old);
              old = el;
              el = el.parentNode;
            }
            el = this;
            while (el) {
              var e = (0, css_select_1.selectOne)(selector, el, {
                xmlMode: true,
                adapter: __assign(__assign({}, matcher_1.default), { getChildren: function(node) {
                  var child = mapChild.get(node);
                  return child && [child];
                }, getSiblings: function(node) {
                  return [node];
                }, findOne, findAll: function() {
                  return [];
                } })
              });
              if (e) {
                return e;
              }
              el = el.parentNode;
            }
            return null;
          };
          HTMLElement2.prototype.appendChild = function(node) {
            node.remove();
            this.childNodes.push(node);
            node.parentNode = this;
            return node;
          };
          Object.defineProperty(HTMLElement2.prototype, "firstChild", {
            /**
             * Get first child node
             * @return {Node | undefined} first child node; or undefined if none
             */
            get: function() {
              return this.childNodes[0];
            },
            enumerable: false,
            configurable: true
          });
          Object.defineProperty(HTMLElement2.prototype, "lastChild", {
            /**
             * Get last child node
             * @return {Node | undefined} last child node; or undefined if none
             */
            get: function() {
              return (0, back_1.default)(this.childNodes);
            },
            enumerable: false,
            configurable: true
          });
          Object.defineProperty(HTMLElement2.prototype, "attrs", {
            /**
             * Get attributes
             * @access private
             * @return {Object} parsed and unescaped attributes
             */
            get: function() {
              if (this._attrs) {
                return this._attrs;
              }
              this._attrs = {};
              var attrs = this.rawAttributes;
              for (var key in attrs) {
                var val = attrs[key] || "";
                this._attrs[key.toLowerCase()] = decode(val);
              }
              return this._attrs;
            },
            enumerable: false,
            configurable: true
          });
          Object.defineProperty(HTMLElement2.prototype, "attributes", {
            get: function() {
              var ret_attrs = {};
              var attrs = this.rawAttributes;
              for (var key in attrs) {
                var val = attrs[key] || "";
                ret_attrs[key] = decode(val);
              }
              return ret_attrs;
            },
            enumerable: false,
            configurable: true
          });
          Object.defineProperty(HTMLElement2.prototype, "rawAttributes", {
            /**
             * Get escaped (as-is) attributes
             * @return {Object} parsed attributes
             */
            get: function() {
              if (this._rawAttrs) {
                return this._rawAttrs;
              }
              var attrs = {};
              if (this.rawAttrs) {
                var re = /([a-zA-Z()[\]#@$.?:][a-zA-Z0-9-_:()[\]#]*)(?:\s*=\s*((?:'[^']*')|(?:"[^"]*")|\S+))?/g;
                var match = void 0;
                while (match = re.exec(this.rawAttrs)) {
                  var key = match[1];
                  var val = match[2] || null;
                  if (val && (val[0] === "'" || val[0] === '"'))
                    val = val.slice(1, val.length - 1);
                  attrs[key] = attrs[key] || val;
                }
              }
              this._rawAttrs = attrs;
              return attrs;
            },
            enumerable: false,
            configurable: true
          });
          HTMLElement2.prototype.removeAttribute = function(key) {
            var _this = this;
            var attrs = this.rawAttributes;
            delete attrs[key];
            if (this._attrs) {
              delete this._attrs[key];
            }
            this.rawAttrs = Object.keys(attrs).map(function(name) {
              var val = _this.quoteAttribute(attrs[name]);
              if (val === "null" || val === '""')
                return name;
              return "".concat(name, "=").concat(val);
            }).join(" ");
            if (key === "id") {
              this.id = "";
            }
            return this;
          };
          HTMLElement2.prototype.hasAttribute = function(key) {
            return key.toLowerCase() in this.attrs;
          };
          HTMLElement2.prototype.getAttribute = function(key) {
            return this.attrs[key.toLowerCase()];
          };
          HTMLElement2.prototype.setAttribute = function(key, value) {
            var _this = this;
            if (arguments.length < 2) {
              throw new Error("Failed to execute 'setAttribute' on 'Element'");
            }
            var k2 = key.toLowerCase();
            var attrs = this.rawAttributes;
            for (var k in attrs) {
              if (k.toLowerCase() === k2) {
                key = k;
                break;
              }
            }
            attrs[key] = String(value);
            if (this._attrs) {
              this._attrs[k2] = decode(attrs[key]);
            }
            this.rawAttrs = Object.keys(attrs).map(function(name) {
              var val = _this.quoteAttribute(attrs[name]);
              if (val === "null" || val === '""')
                return name;
              return "".concat(name, "=").concat(val);
            }).join(" ");
            if (key === "id") {
              this.id = value;
            }
            return this;
          };
          HTMLElement2.prototype.setAttributes = function(attributes) {
            var _this = this;
            if (this._attrs) {
              delete this._attrs;
            }
            if (this._rawAttrs) {
              delete this._rawAttrs;
            }
            this.rawAttrs = Object.keys(attributes).map(function(name) {
              var val = attributes[name];
              if (val === "null" || val === '""')
                return name;
              return "".concat(name, "=").concat(_this.quoteAttribute(String(val)));
            }).join(" ");
            return this;
          };
          HTMLElement2.prototype.insertAdjacentHTML = function(where, html) {
            var _a, _b, _c;
            var _this = this;
            if (arguments.length < 2) {
              throw new Error("2 arguments required");
            }
            var p = parse2(html, this._parseOptions);
            if (where === "afterend") {
              var idx = this.parentNode.childNodes.findIndex(function(child) {
                return child === _this;
              });
              resetParent(p.childNodes, this.parentNode);
              (_a = this.parentNode.childNodes).splice.apply(_a, __spreadArray([idx + 1, 0], p.childNodes, false));
            } else if (where === "afterbegin") {
              resetParent(p.childNodes, this);
              (_b = this.childNodes).unshift.apply(_b, p.childNodes);
            } else if (where === "beforeend") {
              p.childNodes.forEach(function(n) {
                _this.appendChild(n);
              });
            } else if (where === "beforebegin") {
              var idx = this.parentNode.childNodes.findIndex(function(child) {
                return child === _this;
              });
              resetParent(p.childNodes, this.parentNode);
              (_c = this.parentNode.childNodes).splice.apply(_c, __spreadArray([idx, 0], p.childNodes, false));
            } else {
              throw new Error("The value provided ('".concat(where, "') is not one of 'beforebegin', 'afterbegin', 'beforeend', or 'afterend'"));
            }
            return this;
          };
          Object.defineProperty(HTMLElement2.prototype, "nextSibling", {
            get: function() {
              if (this.parentNode) {
                var children2 = this.parentNode.childNodes;
                var i = 0;
                while (i < children2.length) {
                  var child = children2[i++];
                  if (this === child)
                    return children2[i] || null;
                }
                return null;
              }
            },
            enumerable: false,
            configurable: true
          });
          Object.defineProperty(HTMLElement2.prototype, "nextElementSibling", {
            get: function() {
              if (this.parentNode) {
                var children2 = this.parentNode.childNodes;
                var i = 0;
                var find = false;
                while (i < children2.length) {
                  var child = children2[i++];
                  if (find) {
                    if (child instanceof HTMLElement2) {
                      return child || null;
                    }
                  } else if (this === child) {
                    find = true;
                  }
                }
                return null;
              }
            },
            enumerable: false,
            configurable: true
          });
          Object.defineProperty(HTMLElement2.prototype, "previousSibling", {
            get: function() {
              if (this.parentNode) {
                var children2 = this.parentNode.childNodes;
                var i = children2.length;
                while (i > 0) {
                  var child = children2[--i];
                  if (this === child)
                    return children2[i - 1] || null;
                }
                return null;
              }
            },
            enumerable: false,
            configurable: true
          });
          Object.defineProperty(HTMLElement2.prototype, "previousElementSibling", {
            get: function() {
              if (this.parentNode) {
                var children2 = this.parentNode.childNodes;
                var i = children2.length;
                var find = false;
                while (i > 0) {
                  var child = children2[--i];
                  if (find) {
                    if (child instanceof HTMLElement2) {
                      return child || null;
                    }
                  } else if (this === child) {
                    find = true;
                  }
                }
                return null;
              }
            },
            enumerable: false,
            configurable: true
          });
          Object.defineProperty(HTMLElement2.prototype, "classNames", {
            get: function() {
              return this.classList.toString();
            },
            enumerable: false,
            configurable: true
          });
          HTMLElement2.prototype.clone = function() {
            return parse2(this.toString(), this._parseOptions).firstChild;
          };
          return HTMLElement2;
        })(node_1.default)
      );
      exports.default = HTMLElement;
      var kMarkupPattern = /<!--[\s\S]*?-->|<(\/?)([a-zA-Z][-.:0-9_a-zA-Z]*)((?:\s+[^>]*?(?:(?:'[^']*')|(?:"[^"]*"))?)*)\s*(\/?)>/g;
      var kAttributePattern = /(?:^|\s)(id|class)\s*=\s*((?:'[^']*')|(?:"[^"]*")|\S+)/gi;
      var kElementsClosedByOpening = {
        li: { li: true, LI: true },
        LI: { li: true, LI: true },
        p: { p: true, div: true, P: true, DIV: true },
        P: { p: true, div: true, P: true, DIV: true },
        b: { div: true, DIV: true },
        B: { div: true, DIV: true },
        td: { td: true, th: true, TD: true, TH: true },
        TD: { td: true, th: true, TD: true, TH: true },
        th: { td: true, th: true, TD: true, TH: true },
        TH: { td: true, th: true, TD: true, TH: true },
        h1: { h1: true, H1: true },
        H1: { h1: true, H1: true },
        h2: { h2: true, H2: true },
        H2: { h2: true, H2: true },
        h3: { h3: true, H3: true },
        H3: { h3: true, H3: true },
        h4: { h4: true, H4: true },
        H4: { h4: true, H4: true },
        h5: { h5: true, H5: true },
        H5: { h5: true, H5: true },
        h6: { h6: true, H6: true },
        H6: { h6: true, H6: true }
      };
      var kElementsClosedByClosing = {
        li: { ul: true, ol: true, UL: true, OL: true },
        LI: { ul: true, ol: true, UL: true, OL: true },
        a: { div: true, DIV: true },
        A: { div: true, DIV: true },
        b: { div: true, DIV: true },
        B: { div: true, DIV: true },
        i: { div: true, DIV: true },
        I: { div: true, DIV: true },
        p: { div: true, DIV: true },
        P: { div: true, DIV: true },
        td: { tr: true, table: true, TR: true, TABLE: true },
        TD: { tr: true, table: true, TR: true, TABLE: true },
        th: { tr: true, table: true, TR: true, TABLE: true },
        TH: { tr: true, table: true, TR: true, TABLE: true }
      };
      var frameflag = "documentfragmentcontainer";
      function base_parse(data, options) {
        var _a, _b;
        if (options === void 0) {
          options = {};
        }
        var voidTag = new void_tag_1.default((_a = options === null || options === void 0 ? void 0 : options.voidTag) === null || _a === void 0 ? void 0 : _a.closingSlash, (_b = options === null || options === void 0 ? void 0 : options.voidTag) === null || _b === void 0 ? void 0 : _b.tags);
        var elements = options.blockTextElements || {
          script: true,
          noscript: true,
          style: true,
          pre: true
        };
        var element_names = Object.keys(elements);
        var kBlockTextElements = element_names.map(function(it) {
          return new RegExp("^".concat(it, "$"), "i");
        });
        var kIgnoreElements = element_names.filter(function(it) {
          return Boolean(elements[it]);
        }).map(function(it) {
          return new RegExp("^".concat(it, "$"), "i");
        });
        function element_should_be_ignore(tag) {
          return kIgnoreElements.some(function(it) {
            return it.test(tag);
          });
        }
        function is_block_text_element(tag) {
          return kBlockTextElements.some(function(it) {
            return it.test(tag);
          });
        }
        var createRange = function(startPos, endPos) {
          return [startPos - frameFlagOffset, endPos - frameFlagOffset];
        };
        var root = new HTMLElement(null, {}, "", null, [0, data.length], voidTag, options);
        var currentParent = root;
        var stack = [root];
        var lastTextPos = -1;
        var noNestedTagIndex = void 0;
        var match;
        data = "<".concat(frameflag, ">").concat(data, "</").concat(frameflag, ">");
        var lowerCaseTagName = options.lowerCaseTagName, fixNestedATags = options.fixNestedATags;
        var dataEndPos = data.length - (frameflag.length + 2);
        var frameFlagOffset = frameflag.length + 2;
        while (match = kMarkupPattern.exec(data)) {
          var matchText = match[0], leadingSlash = match[1], tagName = match[2], attributes = match[3], closingSlash = match[4];
          var matchLength = matchText.length;
          var tagStartPos = kMarkupPattern.lastIndex - matchLength;
          var tagEndPos = kMarkupPattern.lastIndex;
          if (lastTextPos > -1) {
            if (lastTextPos + matchLength < tagEndPos) {
              var text7 = data.substring(lastTextPos, tagStartPos);
              currentParent.appendChild(new text_1.default(text7, currentParent, createRange(lastTextPos, tagStartPos)));
            }
          }
          lastTextPos = kMarkupPattern.lastIndex;
          if (tagName === frameflag)
            continue;
          if (matchText[1] === "!") {
            if (options.comment) {
              var text7 = data.substring(tagStartPos + 4, tagEndPos - 3);
              currentParent.appendChild(new comment_1.default(text7, currentParent, createRange(tagStartPos, tagEndPos)));
            }
            continue;
          }
          if (lowerCaseTagName)
            tagName = tagName.toLowerCase();
          if (!leadingSlash) {
            var attrs = {};
            for (var attMatch = void 0; attMatch = kAttributePattern.exec(attributes); ) {
              var key = attMatch[1], val = attMatch[2];
              var isQuoted = val[0] === "'" || val[0] === '"';
              attrs[key.toLowerCase()] = isQuoted ? val.slice(1, val.length - 1) : val;
            }
            var parentTagName = currentParent.rawTagName;
            if (!closingSlash && kElementsClosedByOpening[parentTagName]) {
              if (kElementsClosedByOpening[parentTagName][tagName]) {
                stack.pop();
                currentParent = (0, back_1.default)(stack);
              }
            }
            if (fixNestedATags && (tagName === "a" || tagName === "A")) {
              if (noNestedTagIndex !== void 0) {
                stack.splice(noNestedTagIndex);
                currentParent = (0, back_1.default)(stack);
              }
              noNestedTagIndex = stack.length;
            }
            var tagEndPos_1 = kMarkupPattern.lastIndex;
            var tagStartPos_1 = tagEndPos_1 - matchLength;
            currentParent = currentParent.appendChild(
              // Initialize range (end position updated later for closed tags)
              new HTMLElement(tagName, attrs, attributes.slice(1), null, createRange(tagStartPos_1, tagEndPos_1), voidTag, options)
            );
            stack.push(currentParent);
            if (is_block_text_element(tagName)) {
              var closeMarkup = "</".concat(tagName, ">");
              var closeIndex = lowerCaseTagName ? data.toLocaleLowerCase().indexOf(closeMarkup, kMarkupPattern.lastIndex) : data.indexOf(closeMarkup, kMarkupPattern.lastIndex);
              var textEndPos = closeIndex === -1 ? dataEndPos : closeIndex;
              if (element_should_be_ignore(tagName)) {
                var text7 = data.substring(tagEndPos_1, textEndPos);
                if (text7.length > 0 && /\S/.test(text7)) {
                  currentParent.appendChild(new text_1.default(text7, currentParent, createRange(tagEndPos_1, textEndPos)));
                }
              }
              if (closeIndex === -1) {
                lastTextPos = kMarkupPattern.lastIndex = data.length + 1;
              } else {
                lastTextPos = kMarkupPattern.lastIndex = closeIndex + closeMarkup.length;
                leadingSlash = "/";
              }
            }
          }
          if (leadingSlash || closingSlash || voidTag.isVoidElement(tagName)) {
            while (true) {
              if (noNestedTagIndex != null && (tagName === "a" || tagName === "A"))
                noNestedTagIndex = void 0;
              if (currentParent.rawTagName === tagName) {
                currentParent.range[1] = createRange(-1, Math.max(lastTextPos, tagEndPos))[1];
                stack.pop();
                currentParent = (0, back_1.default)(stack);
                break;
              } else {
                var parentTagName = currentParent.tagName;
                if (kElementsClosedByClosing[parentTagName]) {
                  if (kElementsClosedByClosing[parentTagName][tagName]) {
                    stack.pop();
                    currentParent = (0, back_1.default)(stack);
                    continue;
                  }
                }
                break;
              }
            }
          }
        }
        return stack;
      }
      exports.base_parse = base_parse;
      function parse2(data, options) {
        if (options === void 0) {
          options = {};
        }
        var stack = base_parse(data, options);
        var root = stack[0];
        var _loop_1 = function() {
          var last = stack.pop();
          var oneBefore = (0, back_1.default)(stack);
          if (last.parentNode && last.parentNode.parentNode) {
            if (last.parentNode === oneBefore && last.tagName === oneBefore.tagName) {
              if (options.parseNoneClosedTags !== true) {
                oneBefore.removeChild(last);
                last.childNodes.forEach(function(child) {
                  oneBefore.parentNode.appendChild(child);
                });
                stack.pop();
              }
            } else {
              if (options.parseNoneClosedTags !== true) {
                oneBefore.removeChild(last);
                last.childNodes.forEach(function(child) {
                  oneBefore.appendChild(child);
                });
              }
            }
          } else {
          }
        };
        while (stack.length > 1) {
          _loop_1();
        }
        return root;
      }
      exports.parse = parse2;
      function resetParent(nodes, parent) {
        return nodes.map(function(node) {
          node.parentNode = parent;
          return node;
        });
      }
    }
  });

  // node_modules/.pnpm/node-html-parser@6.1.13/node_modules/node-html-parser/dist/parse.js
  var require_parse2 = __commonJS({
    "node_modules/.pnpm/node-html-parser@6.1.13/node_modules/node-html-parser/dist/parse.js"(exports) {
      "use strict";
      Object.defineProperty(exports, "__esModule", { value: true });
      exports.default = void 0;
      var html_1 = require_html();
      Object.defineProperty(exports, "default", { enumerable: true, get: function() {
        return html_1.parse;
      } });
    }
  });

  // node_modules/.pnpm/node-html-parser@6.1.13/node_modules/node-html-parser/dist/valid.js
  var require_valid = __commonJS({
    "node_modules/.pnpm/node-html-parser@6.1.13/node_modules/node-html-parser/dist/valid.js"(exports) {
      "use strict";
      Object.defineProperty(exports, "__esModule", { value: true });
      var html_1 = require_html();
      function valid(data, options) {
        if (options === void 0) {
          options = {};
        }
        var stack = (0, html_1.base_parse)(data, options);
        return Boolean(stack.length === 1);
      }
      exports.default = valid;
    }
  });

  // node_modules/.pnpm/node-html-parser@6.1.13/node_modules/node-html-parser/dist/index.js
  var require_dist = __commonJS({
    "node_modules/.pnpm/node-html-parser@6.1.13/node_modules/node-html-parser/dist/index.js"(exports) {
      "use strict";
      var __importDefault = exports && exports.__importDefault || function(mod) {
        return mod && mod.__esModule ? mod : { "default": mod };
      };
      Object.defineProperty(exports, "__esModule", { value: true });
      exports.NodeType = exports.TextNode = exports.Node = exports.valid = exports.CommentNode = exports.HTMLElement = exports.parse = void 0;
      var comment_1 = __importDefault(require_comment());
      exports.CommentNode = comment_1.default;
      var html_1 = __importDefault(require_html());
      exports.HTMLElement = html_1.default;
      var node_1 = __importDefault(require_node());
      exports.Node = node_1.default;
      var text_1 = __importDefault(require_text());
      exports.TextNode = text_1.default;
      var type_1 = __importDefault(require_type());
      exports.NodeType = type_1.default;
      var parse_1 = __importDefault(require_parse2());
      var valid_1 = __importDefault(require_valid());
      exports.valid = valid_1.default;
      function parse2(data, options) {
        if (options === void 0) {
          options = {};
        }
        return (0, parse_1.default)(data, options);
      }
      exports.default = parse2;
      exports.parse = parse2;
      parse2.parse = parse_1.default;
      parse2.HTMLElement = html_1.default;
      parse2.CommentNode = comment_1.default;
      parse2.valid = valid_1.default;
      parse2.Node = node_1.default;
      parse2.TextNode = text_1.default;
      parse2.NodeType = type_1.default;
    }
  });

  // node_modules/.pnpm/node-html-markdown@2.0.0/node_modules/node-html-markdown/dist/utilities.js
  var require_utilities = __commonJS({
    "node_modules/.pnpm/node-html-markdown@2.0.0/node_modules/node-html-markdown/dist/utilities.js"(exports) {
      "use strict";
      Object.defineProperty(exports, "__esModule", { value: true });
      exports.nodeHtmlParserConfig = exports.truthyStr = exports.getTrailingWhitespaceInfo = exports.isWhiteSpaceOnly = exports.surround = exports.trimNewLines = void 0;
      exports.splitSpecial = splitSpecial;
      exports.tagSurround = tagSurround;
      exports.parseHTML = parseHTML;
      exports.getChildNodes = getChildNodes;
      exports.perfStart = perfStart;
      exports.perfStop = perfStop;
      var trimNewLines = (s) => s.replace(/^\n+|\n+$/g, "");
      exports.trimNewLines = trimNewLines;
      var surround = (source, surroundStr) => `${surroundStr}${source}${surroundStr}`;
      exports.surround = surround;
      var isWhiteSpaceOnly = (s) => !/\S/.test(s);
      exports.isWhiteSpaceOnly = isWhiteSpaceOnly;
      function splitSpecial(s) {
        const lines = [];
        const strLen = s.length;
        for (let i = 0, startPos = 0; i < strLen; ++i) {
          let char = s.charAt(i);
          let newLineChar = "";
          if (char === "\r")
            newLineChar = s.charAt(i + 1) === "\n" ? "\r\n" : char;
          else if (char === "\n")
            newLineChar = char;
          const endPos = newLineChar ? i : i === strLen - 1 ? i + 1 : void 0;
          if (endPos === void 0)
            continue;
          lines.push({
            text: s.slice(startPos, endPos),
            newLineChar
          });
          startPos = endPos + newLineChar.length;
          if (newLineChar.length > 1)
            ++i;
        }
        return lines;
      }
      function tagSurround(content, surroundStr) {
        const nestedSurroundStrIndex = content.indexOf(surroundStr);
        if (nestedSurroundStrIndex >= 0)
          content = content.replace(new RegExp(`([^\\\\])\\${surroundStr.split("").join("\\")}`, "gm"), "$1");
        const lines = splitSpecial(content);
        let res = "";
        for (const { text: text7, newLineChar } of lines) {
          let i = 0;
          let startPos = void 0;
          let endPos = void 0;
          while (i >= 0 && i < text7.length) {
            if (/[\S]/.test(text7[i])) {
              if (startPos === void 0) {
                startPos = i;
                i = text7.length;
              } else {
                endPos = i;
                i = NaN;
              }
            }
            if (startPos === void 0)
              ++i;
            else
              --i;
          }
          if (startPos === void 0) {
            res += text7 + newLineChar;
            continue;
          }
          if (endPos === void 0)
            endPos = text7.length - 1;
          const leadingSpace = startPos > 0 ? text7[startPos - 1] : "";
          const trailingSpace = endPos < text7.length - 1 ? text7[endPos + 1] : "";
          const slicedText = text7.slice(startPos, endPos + 1);
          res += leadingSpace + surroundStr + slicedText + surroundStr + trailingSpace + newLineChar;
        }
        return res;
      }
      var getTrailingWhitespaceInfo = (s) => {
        const res = { whitespace: 0, newLines: 0 };
        const minI = Math.max(s.length - 10, 0);
        for (let i = s.length - 1; i >= minI; --i) {
          const token = s.slice(i, i + 1);
          if (!/\s/.test(token))
            break;
          ++res.whitespace;
          if (["\r", "\n"].includes(token))
            ++res.newLines;
        }
        return res;
      };
      exports.getTrailingWhitespaceInfo = getTrailingWhitespaceInfo;
      var truthyStr = (v, value) => v ? value !== void 0 ? value : String(v) : "";
      exports.truthyStr = truthyStr;
      exports.nodeHtmlParserConfig = {
        lowerCaseTagName: true,
        comment: false,
        fixNestedATags: true,
        blockTextElements: {
          script: false,
          noscript: false,
          style: false
        }
      };
      function tryParseWithNativeDom(html) {
        try {
          if (!((window === null || window === void 0 ? void 0 : window.DOMParser) && new window.DOMParser().parseFromString("", "text/html")))
            return void 0;
        } catch (_a) {
          return void 0;
        }
        let doc;
        try {
          doc = document.implementation.createHTMLDocument("").open();
        } catch (e) {
          const { ActiveXObject } = window;
          if (ActiveXObject) {
            const doc2 = ActiveXObject("htmlfile");
            doc2.designMode = "on";
            return doc2.open();
          }
          throw e;
        }
        doc.write("<node-html-markdown>" + html + "</node-html-markdown>");
        doc.close();
        return doc.documentElement;
      }
      var getNodeHtmlParser = () => {
        try {
          return require_dist().parse;
        } catch (_a) {
          return void 0;
        }
      };
      function parseHTML(html, options) {
        let nodeHtmlParse;
        perfStart("parse");
        let el;
        if (options.preferNativeParser) {
          try {
            el = tryParseWithNativeDom(html);
          } catch (e) {
            nodeHtmlParse = getNodeHtmlParser();
            if (nodeHtmlParse)
              console.warn("Native DOM parser encountered an error during parse", e);
            else
              throw e;
          }
        } else
          nodeHtmlParse = getNodeHtmlParser();
        if (!el)
          el = nodeHtmlParse(html, exports.nodeHtmlParserConfig);
        perfStop("parse");
        return el;
      }
      function getChildNodes(node) {
        if (!isNodeList(node.childNodes))
          return node.childNodes;
        const res = [];
        node.childNodes.forEach((n) => res.push(n));
        return res;
        function isNodeList(v) {
          return v != null || typeof v[Symbol.iterator] === "function";
        }
      }
      function perfStart(label) {
        if (void 0)
          console.time(label);
      }
      function perfStop(label) {
        if (void 0)
          console.timeEnd(label);
      }
    }
  });

  // node_modules/.pnpm/node-html-markdown@2.0.0/node_modules/node-html-markdown/dist/config.js
  var require_config = __commonJS({
    "node_modules/.pnpm/node-html-markdown@2.0.0/node_modules/node-html-markdown/dist/config.js"(exports) {
      "use strict";
      Object.defineProperty(exports, "__esModule", { value: true });
      exports.aTagTranslatorConfig = exports.defaultCodeBlockTranslators = exports.tableCellTranslatorConfig = exports.tableRowTranslatorConfig = exports.tableTranslatorConfig = exports.defaultTranslators = exports.defaultOptions = exports.contentlessElements = exports.defaultIgnoreElements = exports.defaultBlockElements = void 0;
      var utilities_1 = require_utilities();
      var translator_1 = require_translator();
      exports.defaultBlockElements = [
        "ADDRESS",
        "ARTICLE",
        "ASIDE",
        "AUDIO",
        "BLOCKQUOTE",
        "BODY",
        "CANVAS",
        "CENTER",
        "DD",
        "DIR",
        "DIV",
        "DL",
        "DT",
        "FIELDSET",
        "FIGCAPTION",
        "FIGURE",
        "FOOTER",
        "FORM",
        "FRAMESET",
        "H1",
        "H2",
        "H3",
        "H4",
        "H5",
        "H6",
        "HEADER",
        "HGROUP",
        "HR",
        "HTML",
        "ISINDEX",
        "LI",
        "MAIN",
        "MENU",
        "NAV",
        "NOFRAMES",
        "NOSCRIPT",
        "OL",
        "OUTPUT",
        "P",
        "PRE",
        "SECTION",
        "TABLE",
        "TBODY",
        "TD",
        "TFOOT",
        "TH",
        "THEAD",
        "TR",
        "UL"
      ];
      exports.defaultIgnoreElements = [
        "AREA",
        "BASE",
        "COL",
        "COMMAND",
        "EMBED",
        "HEAD",
        "INPUT",
        "KEYGEN",
        "LINK",
        "META",
        "PARAM",
        "SCRIPT",
        "SOURCE",
        "STYLE",
        "TRACK",
        "WBR"
      ];
      exports.contentlessElements = ["BR", "HR", "IMG"];
      exports.defaultOptions = Object.freeze({
        preferNativeParser: false,
        codeFence: "```",
        bulletMarker: "*",
        indent: "  ",
        codeBlockStyle: "fenced",
        emDelimiter: "_",
        strongDelimiter: "**",
        strikeDelimiter: "~~",
        maxConsecutiveNewlines: 3,
        /**
         * Character:               Affects:                       Example:
         *
         *     \                      Escaping                        \-
         *     `                      Code                            `` code ``,  ```lang\n code block \n```
         *     *                      Bullet & Separators             * item,  ***
         *     _                      Bold, Italics, Separator        _italic_,  __bold__,  ^___
         *     ~                      Strikethrough, Code             ~~strike~~,  ~~~lang\n code block \n~~~
         *     [                      Url                             [caption](url)
         *     ]                      Url                             [caption](url)
         */
        globalEscape: [/[\\`*_~\[\]]/gm, "\\$&"],
        /**
         * Note:  The following compiled pattern was selected after perf testing various alternatives.
         *        Please be mindful of performance if updating/changing it.
         *
         * Sequence:                Affects:                        Example:
         *
         *    +(space)                Bullets                         + item
         *    =                       Heading                         heading\n====
         *    #{1,6}(space)           Heading                         ## Heading
         *    >                       Blockquote                      > quote
         *    -                       Bullet, Header, Separator       - item, heading\n---, ---
         *    \d+\.(space)            Numbered list item              1. Item
         */
        lineStartEscape: [
          /^(\s*?)((?:\+\s)|(?:[=>-])|(?:#{1,6}\s))|(?:(\d+)(\.\s))/gm,
          "$1$3\\$2$4"
        ],
        useInlineLinks: true
      });
      exports.defaultTranslators = {
        /* Pre-formatted text */
        "pre": { noEscape: true, preserveWhitespace: true },
        /* Line break */
        "br": { content: `  
`, recurse: false },
        /* Horizontal Rule*/
        "hr": { content: "---", recurse: false },
        /* Headings */
        "h1,h2,h3,h4,h5,h6": ({ node }) => ({
          prefix: "#".repeat(+node.tagName.charAt(1)) + " "
        }),
        /* Bold / Strong */
        "strong,b": {
          spaceIfRepeatingChar: true,
          postprocess: ({ content, options: { strongDelimiter } }) => (0, utilities_1.isWhiteSpaceOnly)(content) ? translator_1.PostProcessResult.RemoveNode : (0, utilities_1.tagSurround)(content, strongDelimiter)
        },
        /* Strikethrough */
        "del,s,strike": {
          spaceIfRepeatingChar: true,
          postprocess: ({ content, options: { strikeDelimiter } }) => (0, utilities_1.isWhiteSpaceOnly)(content) ? translator_1.PostProcessResult.RemoveNode : (0, utilities_1.tagSurround)(content, strikeDelimiter)
        },
        /* Italic / Emphasis */
        "em,i": {
          spaceIfRepeatingChar: true,
          postprocess: ({ content, options: { emDelimiter } }) => (0, utilities_1.isWhiteSpaceOnly)(content) ? translator_1.PostProcessResult.RemoveNode : (0, utilities_1.tagSurround)(content, emDelimiter)
        },
        /* Lists (ordered & unordered) */
        "ol,ul": ({ listKind }) => ({
          surroundingNewlines: listKind ? 1 : 2
        }),
        /* List Item */
        "li": ({ options: { bulletMarker, indent }, indentLevel, listKind, listItemNumber }) => {
          const indentationLevel = +(indentLevel || 0);
          return {
            prefix: indent.repeat(+(indentLevel || 0)) + (listKind === "OL" && listItemNumber !== void 0 ? `${listItemNumber}. ` : `${bulletMarker} `),
            surroundingNewlines: 1,
            postprocess: ({ content }) => (0, utilities_1.isWhiteSpaceOnly)(content) ? translator_1.PostProcessResult.RemoveNode : content.trim().replace(/([^\r\n])(?:\r?\n)+(?!\s*[-*+]|\s*\d+\.|\s*\|)/g, `$1  
${indent.repeat(indentationLevel)}`).replace(/(\S+?)[^\S\r\n]+$/gm, "$1  ")
          };
        },
        /* Block Quote */
        "blockquote": {
          postprocess: ({ content }) => (0, utilities_1.trimNewLines)(content).replace(/^(>*)[^\S\r\n]?/gm, `>$1 `)
        },
        /* Code (block / inline) */
        "code": ({ node, parent, options: { codeFence, codeBlockStyle }, visitor }) => {
          var _a, _b;
          const isCodeBlock = ["PRE", "WRAPPED-PRE"].includes(parent === null || parent === void 0 ? void 0 : parent.tagName) && parent.childNodes.length < 2;
          if (!isCodeBlock)
            return {
              spaceIfRepeatingChar: true,
              noEscape: true,
              postprocess: ({ content }) => {
                var _a2, _b2;
                const delimiter = "`" + (((_b2 = (_a2 = content.match(/`+/g)) === null || _a2 === void 0 ? void 0 : _a2.sort((a, b) => b.length - a.length)) === null || _b2 === void 0 ? void 0 : _b2[0]) || "");
                const padding = delimiter.length > 1 ? " " : "";
                return (0, utilities_1.surround)((0, utilities_1.surround)(content, padding), delimiter);
              }
            };
          if (codeBlockStyle === "fenced") {
            const language = ((_b = (_a = node.getAttribute("class")) === null || _a === void 0 ? void 0 : _a.match(/language-(\S+)/)) === null || _b === void 0 ? void 0 : _b[1]) || "";
            return {
              noEscape: true,
              preserveWhitespace: true,
              prefix: codeFence + language + "\n",
              postfix: "\n" + codeFence,
              childTranslators: visitor.instance.codeBlockTranslators
            };
          } else {
            return {
              noEscape: true,
              preserveWhitespace: true,
              postprocess: ({ content }) => content.replace(/^/gm, "    "),
              childTranslators: visitor.instance.codeBlockTranslators
            };
          }
        },
        /* Table */
        "table": ({ visitor }) => ({
          surroundingNewlines: 2,
          childTranslators: visitor.instance.tableTranslators,
          postprocess: ({ content, nodeMetadata, node }) => {
            const rawRows = (0, utilities_1.splitSpecial)(content).map(({ text: text7 }) => text7.replace(/^(?:\|)?(.+)\s*\|\s*$/, "$1"));
            const rows = [];
            let colWidth = [];
            for (const row of rawRows) {
              if (!row)
                continue;
              const cols = row.split(" |").map((c, i) => {
                c = c.trim();
                if (colWidth.length < i + 1 || colWidth[i] < c.length)
                  colWidth[i] = c.length;
                return c;
              });
              rows.push(cols);
            }
            if (rows.length < 1)
              return translator_1.PostProcessResult.RemoveNode;
            const maxCols = colWidth.length;
            let res = "";
            const caption = nodeMetadata.get(node).tableMeta.caption;
            if (caption)
              res += caption + "\n";
            rows.forEach((cols, rowNumber) => {
              var _a;
              res += "| ";
              for (let i = 0; i < maxCols; i++) {
                let c = (_a = cols[i]) !== null && _a !== void 0 ? _a : "";
                c += " ".repeat(Math.max(0, colWidth[i] - c.length));
                res += c + " |" + (i < maxCols - 1 ? " " : "");
              }
              res += "\n";
              if (rowNumber === 0)
                res += "|" + colWidth.map((w) => " " + "-".repeat(w) + " |").join("") + "\n";
            });
            return res;
          }
        }),
        /* Table Columns */
        "td,th": { preserveIfEmpty: true },
        /* Link */
        "a": ({ node, options, visitor }) => {
          const href = node.getAttribute("href");
          if (!href)
            return {};
          let encodedHref = "";
          for (const chr of href) {
            switch (chr) {
              case "(":
                encodedHref += "%28";
                break;
              case ")":
                encodedHref += "%29";
                break;
              case "_":
                encodedHref += "%5F";
                break;
              case "*":
                encodedHref += "%2A";
                break;
              default:
                encodedHref += chr;
            }
          }
          const title = node.getAttribute("title");
          if (node.textContent === href && options.useInlineLinks)
            return { content: `<${encodedHref}>` };
          return {
            postprocess: ({ content }) => content.replace(/(?:\r?\n)+/g, " "),
            childTranslators: visitor.instance.aTagTranslators,
            prefix: "[",
            postfix: "]" + (!options.useLinkReferenceDefinitions ? `(${encodedHref}${title ? ` "${title}"` : ""})` : `[${visitor.addOrGetUrlDefinition(encodedHref)}]`)
          };
        },
        /* Image */
        "img": ({ node, options }) => {
          const src = node.getAttribute("src") || "";
          if (!src || !options.keepDataImages && /^data:/i.test(src))
            return { ignore: true };
          const alt = node.getAttribute("alt") || "";
          const title = node.getAttribute("title") || "";
          return {
            content: `![${alt}](${src}${title && ` "${title}"`})`,
            recurse: false
          };
        }
      };
      exports.tableTranslatorConfig = {
        /* Table Caption */
        "caption": ({ visitor }) => ({
          surroundingNewlines: false,
          childTranslators: visitor.instance.tableCellTranslators,
          postprocess: ({ content, nodeMetadata, node }) => {
            const caption = content.replace(/(?:\r?\n)+/g, " ").trim();
            if (caption)
              nodeMetadata.get(node).tableMeta.caption = "__" + caption + "__";
            return translator_1.PostProcessResult.RemoveNode;
          }
        }),
        /* Table row */
        "tr": ({ visitor }) => ({
          surroundingNewlines: false,
          childTranslators: visitor.instance.tableRowTranslators,
          postfix: "\n",
          prefix: "| ",
          postprocess: ({ content }) => !/ \|\s*$/.test(content) ? translator_1.PostProcessResult.RemoveNode : content
        }),
        /* Table cell, (header cell) */
        "th,td": ({ visitor }) => ({
          surroundingNewlines: false,
          childTranslators: visitor.instance.tableCellTranslators,
          prefix: " ",
          postfix: " |",
          postprocess: ({ content }) => (0, utilities_1.trimNewLines)(content).replace("|", "\\|").replace(/(?:\r?\n)+/g, " ").trim()
        })
      };
      exports.tableRowTranslatorConfig = {
        "th,td": exports.tableTranslatorConfig["th,td"]
      };
      exports.tableCellTranslatorConfig = {
        "a": exports.defaultTranslators["a"],
        "strong,b": exports.defaultTranslators["strong,b"],
        "del,s,strike": exports.defaultTranslators["del,s,strike"],
        "em,i": exports.defaultTranslators["em,i"],
        "img": exports.defaultTranslators["img"]
      };
      exports.defaultCodeBlockTranslators = {
        "br": { content: `
`, recurse: false },
        "hr": { content: "---", recurse: false },
        "h1,h2,h3,h4,h5,h6": { prefix: "[", postfix: "]" },
        "img": { recurse: false },
        // Block elements should not add newlines in code blocks (fixes #52, #24)
        "div,p,section,article,aside,header,footer,main,nav": { surroundingNewlines: false },
        "ol,ul,li": { surroundingNewlines: false },
        "table,thead,tbody,tfoot,tr,td,th": { surroundingNewlines: false },
        "blockquote,pre": { surroundingNewlines: false },
        "dl,dt,dd": { surroundingNewlines: false }
      };
      exports.aTagTranslatorConfig = {
        "br": { content: "\n", recurse: false },
        "hr": { content: "\n", recurse: false },
        "pre": exports.defaultTranslators["pre"],
        "strong,b": exports.defaultTranslators["strong,b"],
        "del,s,strike": exports.defaultTranslators["del,s,strike"],
        "em,i": exports.defaultTranslators["em,i"],
        "img": exports.defaultTranslators["img"]
      };
    }
  });

  // node_modules/.pnpm/node-html-markdown@2.0.0/node_modules/node-html-markdown/dist/nodes.js
  var require_nodes = __commonJS({
    "node_modules/.pnpm/node-html-markdown@2.0.0/node_modules/node-html-markdown/dist/nodes.js"(exports) {
      "use strict";
      Object.defineProperty(exports, "__esModule", { value: true });
      exports.isElementNode = exports.isCommentNode = exports.isTextNode = exports.CommentNode = exports.NodeType = void 0;
      var node_html_parser_1 = require_dist();
      Object.defineProperty(exports, "CommentNode", { enumerable: true, get: function() {
        return node_html_parser_1.CommentNode;
      } });
      Object.defineProperty(exports, "NodeType", { enumerable: true, get: function() {
        return node_html_parser_1.NodeType;
      } });
      var isTextNode = (node) => node.nodeType === node_html_parser_1.NodeType.TEXT_NODE;
      exports.isTextNode = isTextNode;
      var isCommentNode = (node) => node.nodeType === node_html_parser_1.NodeType.COMMENT_NODE;
      exports.isCommentNode = isCommentNode;
      var isElementNode = (node) => node.nodeType === node_html_parser_1.NodeType.ELEMENT_NODE;
      exports.isElementNode = isElementNode;
    }
  });

  // node_modules/.pnpm/node-html-markdown@2.0.0/node_modules/node-html-markdown/dist/visitor.js
  var require_visitor = __commonJS({
    "node_modules/.pnpm/node-html-markdown@2.0.0/node_modules/node-html-markdown/dist/visitor.js"(exports) {
      "use strict";
      Object.defineProperty(exports, "__esModule", { value: true });
      exports.Visitor = void 0;
      exports.getMarkdownForHtmlNodes = getMarkdownForHtmlNodes;
      var nodes_1 = require_nodes();
      var utilities_1 = require_utilities();
      var translator_1 = require_translator();
      var config_1 = require_config();
      var Visitor = class {
        constructor(instance, rootNode, fileName) {
          this.instance = instance;
          this.rootNode = rootNode;
          this.fileName = fileName;
          this.nodeMetadata = /* @__PURE__ */ new Map();
          this.urlDefinitions = [];
          this.result = {
            text: "",
            trailingNewlineStats: {
              whitespace: 0,
              newLines: 0
            }
          };
          this.options = instance.options;
          this.optimizeTree(rootNode);
          this.visitNode(rootNode);
        }
        /* ********************************************************* */
        // region: Methods
        /* ********************************************************* */
        addOrGetUrlDefinition(url) {
          let id = this.urlDefinitions.findIndex((u) => u === url);
          if (id < 0)
            id = this.urlDefinitions.push(url) - 1;
          return id + 1;
        }
        appendResult(s, startPos, spaceIfRepeatingChar) {
          if (!s && startPos === void 0)
            return;
          const { result } = this;
          if (startPos !== void 0)
            result.text = result.text.substr(0, startPos);
          result.text += (spaceIfRepeatingChar && result.text.slice(-1) === s[0] ? " " : "") + s;
          result.trailingNewlineStats = (0, utilities_1.getTrailingWhitespaceInfo)(result.text);
        }
        appendNewlines(count) {
          const { newLines } = this.result.trailingNewlineStats;
          this.appendResult("\n".repeat(Math.max(0, +count - newLines)));
        }
        // endregion
        /* ********************************************************* */
        // region: Internal Methods
        /* ********************************************************* */
        /**
         * Optimize tree, flagging nodes that have usable content
         */
        optimizeTree(node) {
          (0, utilities_1.perfStart)("Optimize tree");
          const { translators } = this.instance;
          (function visit(node2) {
            let res = false;
            if ((0, nodes_1.isTextNode)(node2) || (0, nodes_1.isElementNode)(node2) && config_1.contentlessElements.includes((node2.tagName || "").toUpperCase())) {
              res = true;
            } else {
              const childNodes = (0, utilities_1.getChildNodes)(node2);
              if (!childNodes.length) {
                const elementNode = node2;
                const translator = elementNode.tagName ? translators.get(elementNode.tagName) : void 0;
                if (typeof translator === "function" || (translator === null || translator === void 0 ? void 0 : translator.preserveIfEmpty))
                  res = true;
              } else
                for (const child of childNodes) {
                  if (!res)
                    res = visit(child);
                  else
                    visit(child);
                }
            }
            return node2.preserve = res;
          })(node);
          (0, utilities_1.perfStop)("Optimize tree");
        }
        /**
         * Apply escaping and custom replacement rules
         */
        processText(text7, metadata) {
          let res = text7;
          if (!(metadata === null || metadata === void 0 ? void 0 : metadata.preserveWhitespace))
            res = res.replace(/\s+/g, " ");
          if (metadata === null || metadata === void 0 ? void 0 : metadata.noEscape)
            return res;
          const { lineStartEscape, globalEscape, textReplace } = this.options;
          res = res.replace(globalEscape[0], globalEscape[1]).replace(lineStartEscape[0], lineStartEscape[1]);
          if (textReplace)
            for (const [pattern, r] of textReplace)
              res = res.replace(pattern, r);
          return res;
        }
        visitNode(node, textOnly, metadata) {
          var _a, _b, _c, _d;
          var _e, _f;
          const { result } = this;
          if (!node.preserve)
            return;
          if ((0, nodes_1.isTextNode)(node)) {
            if (node.wholeText) {
              (_a = (_e = node).text) !== null && _a !== void 0 ? _a : _e.text = node.wholeText;
              (_b = (_f = node).trimmedText) !== null && _b !== void 0 ? _b : _f.trimmedText = (0, utilities_1.trimNewLines)(node.wholeText);
            }
            if (node.isWhitespace && !(metadata === null || metadata === void 0 ? void 0 : metadata.preserveWhitespace)) {
              return !result.text.length || result.trailingNewlineStats.whitespace > 0 ? void 0 : this.appendResult(" ");
            }
            const sourceText = (metadata === null || metadata === void 0 ? void 0 : metadata.preserveWhitespace) ? node.text : node.text || node.trimmedText;
            let processedText = this.processText(sourceText, metadata);
            if (!(metadata === null || metadata === void 0 ? void 0 : metadata.preserveWhitespace) && processedText) {
              if (sourceText && /^\n/.test(sourceText))
                processedText = processedText.replace(/^ /, "");
              if (sourceText && !/\s$/.test(sourceText))
                processedText = processedText.replace(/ +$/, "");
            }
            return this.appendResult(processedText);
          }
          if (textOnly || !(0, nodes_1.isElementNode)(node))
            return;
          const tagNameUpper = (node.tagName || "").toUpperCase();
          const translatorCfgOrFactory = tagNameUpper ? (metadata === null || metadata === void 0 ? void 0 : metadata.translators) ? metadata.translators[tagNameUpper] : this.instance.translators.get(node.tagName) : void 0;
          switch (tagNameUpper) {
            case "UL":
            case "OL":
              metadata = Object.assign(Object.assign({}, metadata), { listItemNumber: 0, listKind: node.tagName, indentLevel: ((_c = metadata === null || metadata === void 0 ? void 0 : metadata.indentLevel) !== null && _c !== void 0 ? _c : -1) + 1 });
              break;
            case "LI":
              if ((metadata === null || metadata === void 0 ? void 0 : metadata.listKind) === "OL")
                metadata.listItemNumber = ((_d = metadata.listItemNumber) !== null && _d !== void 0 ? _d : 0) + 1;
              break;
            case "PRE":
              metadata = Object.assign(Object.assign({}, metadata), { preserveWhitespace: true });
              break;
            case "TABLE":
              metadata = Object.assign(Object.assign({}, metadata), { tableMeta: {
                node
              } });
          }
          if (metadata)
            this.nodeMetadata.set(node, metadata);
          if (!translatorCfgOrFactory) {
            for (const child of (0, utilities_1.getChildNodes)(node))
              this.visitNode(child, textOnly, metadata);
            return;
          }
          let cfg;
          let ctx;
          if (!(0, translator_1.isTranslatorConfig)(translatorCfgOrFactory)) {
            ctx = (0, translator_1.createTranslatorContext)(this, node, metadata, translatorCfgOrFactory.base);
            cfg = Object.assign(Object.assign({}, translatorCfgOrFactory.base), translatorCfgOrFactory(ctx));
          } else
            cfg = translatorCfgOrFactory;
          if (cfg.ignore)
            return;
          if (cfg.noEscape && !(metadata === null || metadata === void 0 ? void 0 : metadata.noEscape)) {
            metadata = Object.assign(Object.assign({}, metadata), { noEscape: cfg.noEscape });
            this.nodeMetadata.set(node, metadata);
          }
          if (cfg.childTranslators && cfg.childTranslators !== (metadata === null || metadata === void 0 ? void 0 : metadata.translators)) {
            metadata = Object.assign(Object.assign({}, metadata), { translators: cfg.childTranslators });
            this.nodeMetadata.set(node, metadata);
          }
          const startPosOuter = result.text.length;
          if (cfg.surroundingNewlines)
            this.appendNewlines(+cfg.surroundingNewlines);
          if (cfg.prefix)
            this.appendResult(cfg.prefix);
          if (typeof cfg.content === "string")
            this.appendResult(cfg.content, void 0, cfg.spaceIfRepeatingChar);
          else {
            const startPos = result.text.length;
            for (const child of (0, utilities_1.getChildNodes)(node))
              this.visitNode(child, cfg.recurse === false, metadata);
            if (cfg.postprocess) {
              const postRes = cfg.postprocess(Object.assign(Object.assign({}, ctx || (0, translator_1.createTranslatorContext)(this, node, metadata)), { content: result.text.substr(startPos) }));
              if (postRes === translator_1.PostProcessResult.RemoveNode) {
                if (node.tagName === "LI" && (metadata === null || metadata === void 0 ? void 0 : metadata.listItemNumber))
                  --metadata.listItemNumber;
                return this.appendResult("", startPosOuter);
              }
              if (typeof postRes === "string")
                this.appendResult(postRes, startPos, cfg.spaceIfRepeatingChar);
            }
          }
          if (cfg.postfix)
            this.appendResult(cfg.postfix);
          if (cfg.surroundingNewlines)
            this.appendNewlines(+cfg.surroundingNewlines);
        }
      };
      exports.Visitor = Visitor;
      function getMarkdownForHtmlNodes(instance, rootNode, fileName) {
        (0, utilities_1.perfStart)("walk");
        const visitor = new Visitor(instance, rootNode, fileName);
        let result = visitor.result.text;
        (0, utilities_1.perfStop)("walk");
        if (instance.options.useLinkReferenceDefinitions) {
          if (/[^\r\n]/.test(result.slice(-1)))
            result += "\n";
          visitor.urlDefinitions.forEach((url, idx) => {
            result += `
[${idx + 1}]: ${url}`;
          });
        }
        const { maxConsecutiveNewlines } = instance.options;
        if (maxConsecutiveNewlines)
          result = result.replace(new RegExp(String.raw`(?:\r?\n\s*)+((?:\r?\n\s*){${maxConsecutiveNewlines}})`, "g"), "$1");
        result = (0, utilities_1.trimNewLines)(result);
        if (result.endsWith(" ") && !result.endsWith("  "))
          result = result.trimEnd();
        return result;
      }
    }
  });

  // node_modules/.pnpm/node-html-markdown@2.0.0/node_modules/node-html-markdown/dist/main.js
  var require_main = __commonJS({
    "node_modules/.pnpm/node-html-markdown@2.0.0/node_modules/node-html-markdown/dist/main.js"(exports) {
      "use strict";
      Object.defineProperty(exports, "__esModule", { value: true });
      exports.NodeHtmlMarkdown = void 0;
      var translator_1 = require_translator();
      var config_1 = require_config();
      var utilities_1 = require_utilities();
      var visitor_1 = require_visitor();
      var NodeHtmlMarkdown2 = class _NodeHtmlMarkdown {
        constructor(options, customTranslators, customCodeBlockTranslators) {
          var _a, _b, _c, _d;
          this.translators = new translator_1.TranslatorCollection();
          this.aTagTranslators = new translator_1.TranslatorCollection();
          this.codeBlockTranslators = new translator_1.TranslatorCollection();
          this.tableTranslators = new translator_1.TranslatorCollection();
          this.tableRowTranslators = new translator_1.TranslatorCollection();
          this.tableCellTranslators = new translator_1.TranslatorCollection();
          this.options = Object.assign(Object.assign({}, config_1.defaultOptions), options);
          const ignoredElements = (_b = (_a = this.options.ignore) === null || _a === void 0 ? void 0 : _a.concat(config_1.defaultIgnoreElements)) !== null && _b !== void 0 ? _b : config_1.defaultIgnoreElements;
          const blockElements = (_d = (_c = this.options.blockElements) === null || _c === void 0 ? void 0 : _c.concat(config_1.defaultBlockElements)) !== null && _d !== void 0 ? _d : config_1.defaultBlockElements;
          blockElements === null || blockElements === void 0 ? void 0 : blockElements.forEach((el) => {
            this.translators.set(el, { surroundingNewlines: 2 });
            this.codeBlockTranslators.set(el, { surroundingNewlines: 2 });
          });
          ignoredElements === null || ignoredElements === void 0 ? void 0 : ignoredElements.forEach((el) => {
            this.translators.set(el, { ignore: true, recurse: false });
            this.codeBlockTranslators.set(el, { ignore: true, recurse: false });
          });
          for (const [elems, cfg] of Object.entries(Object.assign(Object.assign({}, config_1.defaultTranslators), customTranslators)))
            this.translators.set(elems, cfg, true);
          for (const [elems, cfg] of Object.entries(Object.assign(Object.assign({}, config_1.defaultCodeBlockTranslators), customCodeBlockTranslators)))
            this.codeBlockTranslators.set(elems, cfg, true);
          for (const [elems, cfg] of Object.entries(config_1.aTagTranslatorConfig))
            this.aTagTranslators.set(elems, cfg, true);
          for (const [elems, cfg] of Object.entries(config_1.tableTranslatorConfig))
            this.tableTranslators.set(elems, cfg, true);
          for (const [elems, cfg] of Object.entries(config_1.tableRowTranslatorConfig))
            this.tableRowTranslators.set(elems, cfg, true);
          for (const [elems, cfg] of Object.entries(config_1.tableCellTranslatorConfig))
            this.tableCellTranslators.set(elems, cfg, true);
          if (!this.options.textReplace)
            this.options.textReplace = [];
          this.options.textReplace.push([/^<!DOCTYPE.*>/gmi, ""]);
        }
        static translate(htmlOrFiles, opt, customTranslators, customCodeBlockTranslators) {
          return _NodeHtmlMarkdown.prototype.translateWorker.call(new _NodeHtmlMarkdown(opt, customTranslators, customCodeBlockTranslators), htmlOrFiles);
        }
        translate(htmlOrFiles) {
          return this.translateWorker(htmlOrFiles);
        }
        // endregion
        /* ********************************************************* */
        // region: Internal Methods
        /* ********************************************************* */
        translateWorker(htmlOrFiles) {
          const inputIsCollection = typeof htmlOrFiles !== "string";
          const inputFiles = !inputIsCollection ? { "default": htmlOrFiles } : htmlOrFiles;
          const outputFiles = {};
          for (const [fileName, html] of Object.entries(inputFiles)) {
            const parsedHtml = (0, utilities_1.parseHTML)(html, this.options);
            outputFiles[fileName] = (0, visitor_1.getMarkdownForHtmlNodes)(this, parsedHtml, fileName !== "default" ? fileName : void 0);
          }
          return inputIsCollection ? outputFiles : outputFiles["default"];
        }
      };
      exports.NodeHtmlMarkdown = NodeHtmlMarkdown2;
    }
  });

  // node_modules/.pnpm/node-html-markdown@2.0.0/node_modules/node-html-markdown/dist/index.js
  var require_dist2 = __commonJS({
    "node_modules/.pnpm/node-html-markdown@2.0.0/node_modules/node-html-markdown/dist/index.js"(exports) {
      "use strict";
      Object.defineProperty(exports, "__esModule", { value: true });
      exports.PostProcessResult = exports.TranslatorCollection = exports.NodeHtmlMarkdown = void 0;
      var main_1 = require_main();
      Object.defineProperty(exports, "NodeHtmlMarkdown", { enumerable: true, get: function() {
        return main_1.NodeHtmlMarkdown;
      } });
      var translator_1 = require_translator();
      Object.defineProperty(exports, "TranslatorCollection", { enumerable: true, get: function() {
        return translator_1.TranslatorCollection;
      } });
      Object.defineProperty(exports, "PostProcessResult", { enumerable: true, get: function() {
        return translator_1.PostProcessResult;
      } });
    }
  });

  // crates/nerve-extensions/js/extensions/atlassian/manifest.ts
  var import_extension_api14 = __toESM(require_extension_api(), 1);

  // crates/nerve-extensions/js/extension-api/errors.ts
  function isArtifactName(name) {
    return /^[\p{L}\p{N}_][\p{L}\p{N} ._-]{0,127}$/u.test(name) && !name.endsWith(" ");
  }

  // crates/nerve-extensions/js/extension-api/artifacts.ts
  var ARTIFACT_PREFIX = "artifact:";
  var MAX_STREAMED_FILE_BYTES = 100 * 1024 * 1024;
  function assertArtifactName(name) {
    if (typeof name !== "string" || !isArtifactName(name)) {
      throw new Error(
        `Invalid artifact name ${JSON.stringify(name)}: use 1-128 letters, digits, spaces, '.', '_' or '-' (no folders, no leading dot).`
      );
    }
    return name;
  }
  function artifactNameOf(nameOrHandle) {
    return assertArtifactName(
      typeof nameOrHandle === "string" && nameOrHandle.startsWith(ARTIFACT_PREFIX) ? nameOrHandle.slice(ARTIFACT_PREFIX.length) : nameOrHandle
    );
  }
  var MEDIA_TYPES = {
    ".png": "image/png",
    ".jpg": "image/jpeg",
    ".jpeg": "image/jpeg",
    ".gif": "image/gif",
    ".webp": "image/webp",
    ".svg": "image/svg+xml",
    ".bmp": "image/bmp",
    ".avif": "image/avif",
    ".mp4": "video/mp4",
    ".m4v": "video/mp4",
    ".webm": "video/webm",
    ".ogv": "video/ogg",
    ".mov": "video/quicktime",
    ".mkv": "video/x-matroska",
    ".mp3": "audio/mpeg",
    ".wav": "audio/wav",
    ".ogg": "audio/ogg",
    ".oga": "audio/ogg",
    ".opus": "audio/ogg",
    ".m4a": "audio/mp4",
    ".aac": "audio/aac",
    ".flac": "audio/flac",
    ".weba": "audio/webm",
    ".pdf": "application/pdf",
    ".txt": "text/plain",
    ".md": "text/markdown",
    ".csv": "text/csv",
    ".json": "application/json",
    ".zip": "application/zip",
    ".docx": "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
    ".xlsx": "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
    ".pptx": "application/vnd.openxmlformats-officedocument.presentationml.presentation"
  };
  function mediaTypeFor(filename) {
    const base = filename.slice(
      Math.max(filename.lastIndexOf("/"), filename.lastIndexOf("\\")) + 1
    );
    const dot = base.lastIndexOf(".");
    const extension = dot > 0 ? base.slice(dot).toLowerCase() : "";
    return MEDIA_TYPES[extension] ?? "application/octet-stream";
  }

  // crates/nerve-extensions/js/extension-api/text.ts
  function closeMatches(input, candidates, limit = 5) {
    const needle = input.trim().toLowerCase();
    if (!needle) return [];
    const scored = [];
    for (const candidate of new Set(candidates)) {
      const hay = candidate.toLowerCase();
      let score;
      if (hay === needle) score = 0;
      else if (hay.includes(needle) || needle.includes(hay)) score = 1;
      else {
        const distance = editDistance(needle, hay);
        if (distance > Math.max(2, Math.floor(needle.length / 3))) continue;
        score = 1 + distance;
      }
      scored.push({ candidate, score });
    }
    return scored.sort(
      (a, b) => a.score - b.score || a.candidate.length - b.candidate.length || a.candidate.localeCompare(b.candidate)
    ).slice(0, limit).map((entry) => entry.candidate);
  }
  function editDistance(a, b) {
    const row = Array.from({ length: b.length + 1 }, (_, i) => i);
    for (let i = 1; i <= a.length; i++) {
      let previous = row[0];
      row[0] = i;
      for (let j = 1; j <= b.length; j++) {
        const current = row[j];
        row[j] = Math.min(
          row[j] + 1,
          row[j - 1] + 1,
          previous + (a[i - 1] === b[j - 1] ? 0 : 1)
        );
        previous = current;
      }
    }
    return row[b.length];
  }

  // crates/nerve-extensions/js/extension-api/host.ts
  function defineHostExtension(definition) {
    return definition;
  }

  // crates/nerve-extensions/js/extensions/atlassian/shared/defaults.ts
  var import_extension_api8 = __toESM(require_extension_api(), 1);

  // crates/nerve-extensions/js/extensions/atlassian/shared/http.ts
  var import_extension_api = __toESM(require_extension_api(), 1);
  var InvalidResponseShape = class extends Error {
  };
  var SNIPPET_LIMIT = 200;
  var anyJson = (value) => value;
  var jsonObject = (value) => {
    if (!isRecord(value))
      throw new InvalidResponseShape("expected a JSON object");
    return value;
  };
  var jsonArray = (value) => {
    if (!Array.isArray(value))
      throw new InvalidResponseShape("expected a JSON array");
    return value;
  };
  function oneOf(first, second) {
    return (value) => {
      try {
        return first(value);
      } catch {
        return second(value);
      }
    };
  }
  function objectWithFields(guards) {
    return (value) => {
      const object = jsonObject(value);
      for (const [key, guard] of Object.entries(guards)) {
        const field2 = object[key];
        if (field2 === void 0 || field2 === null) continue;
        if (!guard(field2)) {
          throw new InvalidResponseShape(`field '${key}' has an unexpected type`);
        }
      }
      return object;
    };
  }
  var isString = (value) => typeof value === "string";
  var isArray = (value) => Array.isArray(value);
  function readAtlassianJson(response, context, parse2) {
    const text7 = response.status === 204 ? "" : response.text;
    let value;
    if (text7.trim()) {
      try {
        value = JSON.parse(text7);
      } catch {
        throw invalidResponse(response, context, text7, "body is not valid JSON");
      }
    }
    try {
      return parse2(value);
    } catch (error) {
      throw invalidResponse(
        response,
        context,
        text7,
        error instanceof Error ? error.message : String(error)
      );
    }
  }
  function invalidResponse(response, context, text7, reason) {
    const label = context.service === "jira" ? "Jira" : "Confluence";
    const snippet = text7.slice(0, SNIPPET_LIMIT);
    return new import_extension_api.ExtensionError(
      "SERVER_ERROR",
      `${label} returned an unexpected response for ${context.method} ${context.path}: ${reason} (HTTP ${response.status}${response.contentType ? `, ${response.contentType}` : ""}${snippet ? `: ${snippet}` : ""}).`
    );
  }
  function isRecord(value) {
    return typeof value === "object" && value !== null && !Array.isArray(value);
  }

  // crates/nerve-extensions/js/extensions/atlassian/confluence/client.ts
  var import_extension_api4 = __toESM(require_extension_api(), 1);

  // crates/nerve-extensions/js/extensions/atlassian/shared/raw-request.ts
  var import_extension_api3 = __toESM(require_extension_api(), 1);

  // crates/nerve-extensions/js/extensions/atlassian/shared/atlassian-error.ts
  var PUBLIC_REASON_LIMIT = 500;
  var SAFE_BODY_LIMIT = 4e3;
  var STATUS_TEXT = {
    400: "Bad Request",
    401: "Unauthorized",
    403: "Forbidden",
    404: "Not Found",
    409: "Conflict",
    413: "Payload Too Large",
    429: "Too Many Requests",
    500: "Internal Server Error",
    502: "Bad Gateway",
    503: "Service Unavailable",
    504: "Gateway Timeout"
  };
  function safeAtlassianError(context) {
    const serviceName = context.service === "jira" ? "Jira" : "Confluence";
    const method2 = context.method.toUpperCase();
    const path = safePath(context.path);
    const body = redactAtlassianText(context.body).slice(0, SAFE_BODY_LIMIT);
    const reason = truncate(
      normalizeReason(reasonFromBody(body)),
      PUBLIC_REASON_LIMIT
    );
    const statusLabel = [context.status, STATUS_TEXT[context.status]].filter(Boolean).join(" ");
    return {
      message: `${serviceName} ${method2} ${path} failed (${statusLabel})${reason ? `: ${reason}` : ""}`,
      reason
    };
  }
  function reasonFromBody(body) {
    if (!body.trim()) return void 0;
    try {
      const value = JSON.parse(body);
      if (!value || typeof value !== "object" || Array.isArray(value)) {
        return normalizeWhitespace(String(value));
      }
      const record5 = value;
      const parts = [];
      if (Array.isArray(record5.errorMessages)) {
        parts.push(
          ...record5.errorMessages.filter(
            (item) => typeof item === "string"
          )
        );
      }
      if (record5.errors && typeof record5.errors === "object") {
        for (const [field2, message] of Object.entries(
          record5.errors
        )) {
          if (typeof message === "string") parts.push(`${field2}: ${message}`);
        }
      }
      for (const key of ["message", "errorMessage", "error"]) {
        if (typeof record5[key] === "string") parts.push(record5[key]);
      }
      return normalizeWhitespace(parts.join("; ")) || normalizeWhitespace(body);
    } catch {
      return normalizeWhitespace(body);
    }
  }
  function redactAtlassianText(value) {
    return value.replaceAll(/\b(Basic|Bearer)\s+[A-Za-z0-9+/=._~-]+/gi, "$1 [redacted]").replaceAll(
      /("?(?:api[_-]?token|access[_-]?token|authorization|password|secret)"?\s*[:=]\s*")([^"]+)(")/gi,
      "$1[redacted]$3"
    ).replaceAll(
      /((?:api[_-]?token|access[_-]?token|authorization|password|secret)\s*[:=]\s*)([^\s,;}]+)/gi,
      "$1[redacted]"
    );
  }
  function safePath(value) {
    try {
      return new URL(value, "https://example.invalid").pathname;
    } catch {
      return value.split("?", 1)[0] || "/";
    }
  }
  function normalizeReason(value) {
    const normalized = value ? normalizeWhitespace(value) : "";
    return normalized || void 0;
  }
  function normalizeWhitespace(value) {
    return value.replace(/\s+/g, " ").trim();
  }
  function truncate(value, limit) {
    if (!value || value.length <= limit) return value;
    return `${value.slice(0, limit - 1)}…`;
  }

  // crates/nerve-extensions/js/extensions/atlassian/shared/errors.ts
  var import_extension_api2 = __toESM(require_extension_api(), 1);
  function codedError(code, message) {
    return new import_extension_api2.ExtensionError(code, message);
  }
  var AtlassianApiError = class extends import_extension_api2.ExtensionError {
    constructor(code, message, status, reason) {
      super(code, message);
      __publicField(this, "status", status);
      __publicField(this, "reason", reason);
      this.name = "AtlassianApiError";
    }
  };
  function hasStatus(error, ...statuses2) {
    return error instanceof AtlassianApiError && statuses2.includes(error.status);
  }
  function orWhenUnsupported(fallback2) {
    return (error) => {
      if (hasStatus(error, 404, 400)) return fallback2();
      throw error;
    };
  }
  function codeForStatus(status) {
    if (status === 400) return "BAD_REQUEST";
    if (status === 401) return "UNAUTHORIZED";
    if (status === 403) return "FORBIDDEN";
    if (status === 404) return "NOT_FOUND";
    if (status === 409) return "CONFLICT";
    if (status === 429) return "RATE_LIMITED";
    return "SERVER_ERROR";
  }

  // crates/nerve-extensions/js/extensions/atlassian/shared/transport.ts
  var ACCOUNT_SETTING = "account";
  var TRANSFER_TIMEOUT_MS = 5 * 6e4;
  var TEXT_RESPONSE_MAX_BYTES = 5 * 1024 * 1024;
  var decoder = new TextDecoder();
  function bodyText(response) {
    const { body } = response;
    return typeof body === "string" ? body : body instanceof Uint8Array ? decoder.decode(body) : "";
  }
  async function send(connection, options) {
    const method2 = (options.method ?? "GET").toUpperCase();
    const response = await connection.ctx.http.request({
      url: options.url.toString(),
      method: method2,
      headers: { Accept: "application/json", ...options.headers },
      ...options.body === void 0 ? {} : { body: options.body },
      auth: { account: ACCOUNT_SETTING },
      response: options.response ?? "text",
      ...options.artifact ? { artifact: options.artifact } : {},
      ...options.timeoutMs === void 0 ? {} : { timeoutMs: options.timeoutMs },
      ...options.maxBytes === void 0 ? {} : { maxBytes: options.maxBytes }
    });
    if (!response.ok) {
      const text7 = bodyText(response);
      const error = safeAtlassianError({
        service: options.service,
        method: method2,
        path: options.errorPath,
        status: response.status,
        body: options.errorReason ? options.errorReason(text7) : text7
      });
      throw new AtlassianApiError(
        codeForStatus(response.status),
        error.message,
        response.status,
        error.reason
      );
    }
    return response;
  }
  async function sendJson(connection, options) {
    const method2 = (options.method ?? "GET").toUpperCase();
    const hasBody = options.body !== void 0 && options.body !== null && method2 !== "GET" && method2 !== "HEAD";
    const response = await send(connection, {
      service: options.service,
      url: options.url,
      method: method2,
      headers: options.headers,
      ...hasBody ? { body: { json: options.body } } : {},
      response: "text",
      timeoutMs: options.timeoutMs,
      maxBytes: options.maxBytes,
      errorPath: options.errorPath,
      errorReason: options.errorReason
    });
    return readJson(
      response,
      { service: options.service, method: method2, path: options.errorPath },
      options.parse ?? anyJson
    );
  }
  function readJson(response, context, parse2) {
    return readAtlassianJson(
      {
        status: response.status,
        contentType: response.headers["content-type"] ?? "",
        text: bodyText(response)
      },
      context,
      parse2
    );
  }

  // crates/nerve-extensions/js/extensions/atlassian/shared/raw-request.ts
  var RAW_METHODS = ["GET", "POST", "PUT", "PATCH", "DELETE"];
  function rawMethod(value) {
    const method2 = typeof value === "string" ? value.toUpperCase() : "";
    if (!RAW_METHODS.includes(method2)) {
      throw new Error(`method must be one of ${RAW_METHODS.join(", ")}.`);
    }
    return method2;
  }
  function rawRequestUrl(siteUrl, path, allowedBases, query) {
    const allowed = allowedBases.map((base) => `${base}…`).join(" or ");
    if (typeof path !== "string" || !path.startsWith("/") || path.startsWith("//")) {
      throw new Error(
        `path must start with a single '/' and be relative to the site: ${allowed}. Absolute URLs are not allowed.`
      );
    }
    const site = new URL(siteUrl);
    const url = new URL(path, site);
    if (url.origin !== site.origin || url.username || url.password || !allowedBases.some((base) => url.pathname.startsWith(base))) {
      throw new Error(`path must be under ${allowed}.`);
    }
    appendRawQuery(url, query);
    return url;
  }
  function appendRawQuery(url, query) {
    if (query === void 0 || query === null) return;
    if (typeof query !== "object" || Array.isArray(query)) {
      throw new Error("query must be an object of names to values.");
    }
    for (const [name, value] of Object.entries(query)) {
      if (value === void 0 || value === null) continue;
      for (const item of Array.isArray(value) ? value : [value]) {
        if (typeof item === "object" && item !== null) {
          throw new Error(`query.${name} must be a string, number or boolean.`);
        }
        url.searchParams.append(name, String(item));
      }
    }
  }
  function isArtifactRef(body) {
    return typeof body === "object" && body !== null && !(body instanceof Uint8Array) && typeof body.handle === "string";
  }
  async function sendRaw(connection, options) {
    const hasBody = options.body !== void 0 && options.body !== null && options.method !== "GET";
    const { binary } = options;
    const response = await send(connection, {
      service: options.service,
      url: options.url,
      method: options.method,
      ...hasBody ? { body: { json: options.body } } : {},
      // Non-textual responses stream to an artifact (up to 100 MB); textual ones stay in memory.
      response: binary ? "artifact" : "text",
      ...binary ? {
        artifact: {
          baseName: binary.base,
          ...binary.extension ? { extension: binary.extension } : {},
          inlineText: true
        }
      } : {},
      errorPath: options.url.pathname
    });
    if (isArtifactRef(response.body)) return response.body.handle;
    const bytes = new TextEncoder().encode(bodyText(response));
    if (bytes.byteLength > TEXT_RESPONSE_MAX_BYTES)
      throw new import_extension_api3.ExtensionError(
        "BAD_REQUEST",
        "Response is larger than 5 MB; narrow the request (fields, limit, paging)."
      );
    const text7 = new TextDecoder().decode(bytes);
    if (!text7.trim()) return null;
    try {
      return JSON.parse(text7);
    } catch {
      return text7;
    }
  }

  // crates/nerve-extensions/js/extensions/atlassian/shared/site-url.ts
  function trimTrailingSlashes(value) {
    let end = value.length;
    while (end > 0 && value.charCodeAt(end - 1) === 47) end -= 1;
    return value.slice(0, end);
  }

  // crates/nerve-extensions/js/extensions/atlassian/confluence/client.ts
  function normalizeSiteUrl(value) {
    let siteUrl = trimTrailingSlashes(value.trim());
    if (siteUrl.endsWith("/wiki")) siteUrl = siteUrl.slice(0, -5);
    return trimTrailingSlashes(siteUrl);
  }
  async function confluenceRequest(connection, options) {
    const apiRoot = options.api === "v1" ? "/wiki/rest/api" : "/wiki/api/v2";
    const url = new URL(`${connection.siteUrl}${apiRoot}${options.path}`);
    appendQuery(url, options.query);
    return await sendJson(connection, {
      service: "confluence",
      url,
      method: options.method,
      body: options.body,
      errorPath: options.path,
      errorReason: (text7) => confluenceErrorReason(text7, options.body),
      timeoutMs: options.timeoutMs,
      parse: options.parse
    });
  }
  var CONFLUENCE_RAW_BASES = [
    "/wiki/api/v2/",
    "/wiki/rest/api/"
  ];
  async function confluenceRawRequest(connection, options) {
    const url = rawRequestUrl(
      connection.siteUrl,
      options.path,
      CONFLUENCE_RAW_BASES,
      options.query
    );
    return await sendRaw(connection, {
      service: "confluence",
      url,
      method: options.method,
      body: options.body,
      binary: options.binary
    });
  }
  async function confluenceAttachmentRequest(connection, options) {
    const path = `/content/${pathSegment(options.pageId)}/child/attachment`;
    const url = new URL(`${connection.siteUrl}/wiki/rest/api${path}`);
    appendQuery(url, options.query);
    const response = await send(connection, {
      service: "confluence",
      url,
      method: options.method,
      headers: { "X-Atlassian-Token": "nocheck" },
      body: { form: options.parts },
      timeoutMs: TRANSFER_TIMEOUT_MS,
      errorPath: path
    });
    return readJson(
      response,
      { service: "confluence", method: options.method, path },
      options.parse
    );
  }
  var DIRECT_DOWNLOAD_MAX_BYTES = 25 * 1024 * 1024;
  async function sendDownload(connection, downloadLink, response, maxBytes) {
    const url = resolveConfluenceDownloadUrl(connection, downloadLink);
    return await send(connection, {
      service: "confluence",
      url,
      headers: { Accept: "*/*" },
      ...response,
      timeoutMs: TRANSFER_TIMEOUT_MS,
      maxBytes,
      errorPath: url.pathname
    });
  }
  async function confluenceDownload(connection, downloadLink) {
    const response = await sendDownload(
      connection,
      downloadLink,
      { response: "bytes" },
      DIRECT_DOWNLOAD_MAX_BYTES
    );
    return response.body instanceof Uint8Array ? response.body : new TextEncoder().encode(bodyText(response));
  }
  async function confluenceDownloadToArtifact(connection, downloadLink, options) {
    const response = await sendDownload(
      connection,
      downloadLink,
      { response: "artifact", artifact: { name: options.name } },
      options.maxBytes ?? MAX_STREAMED_FILE_BYTES
    );
    return response.body;
  }
  function resolveConfluenceDownloadUrl(connection, downloadLink) {
    const trimmed = downloadLink.trim();
    if (/^https?:\/\//i.test(trimmed)) {
      const absoluteUrl = new URL(trimmed);
      const configuredOrigin = new URL(connection.siteUrl).origin;
      if (absoluteUrl.origin !== configuredOrigin) {
        throw new import_extension_api4.ExtensionError(
          "DENIED",
          "Confluence attachment download URL is outside the configured site."
        );
      }
      return absoluteUrl;
    }
    const path = trimmed.startsWith("/") ? trimmed : `/${trimmed}`;
    const wikiPath = path === "/wiki" || path.startsWith("/wiki/") ? path : `/wiki${path}`;
    return new URL(`${connection.siteUrl}${wikiPath}`);
  }
  function appendQuery(url, query) {
    for (const [key, value] of Object.entries(query ?? {})) {
      if (value === void 0) continue;
      if (Array.isArray(value)) {
        for (const item of value) url.searchParams.append(key, String(item));
      } else {
        url.searchParams.set(key, String(value));
      }
    }
  }
  function confluenceErrorReason(body, requestBody) {
    let parsed;
    try {
      parsed = JSON.parse(body);
    } catch {
      return body;
    }
    if (!parsed || typeof parsed !== "object") return body;
    const record5 = parsed;
    const parts = [];
    const text7 = (value) => typeof value === "string" && value.trim() ? [value.trim()] : [];
    if (Array.isArray(record5.errors)) {
      for (const item of record5.errors) {
        const entry = item ?? {};
        parts.push(...text7(entry.detail ?? entry.title));
      }
    }
    const data = record5.data;
    if (Array.isArray(data?.errors)) {
      for (const item of data.errors) {
        const message = item?.message;
        parts.push(
          ...text7(
            typeof message === "object" && message ? message.translation ?? message.key : message
          )
        );
      }
    }
    if (parts.length === 0) parts.push(...text7(record5.message));
    if (parts.length === 0) return body;
    const reason = [...new Set(parts)].join("; ");
    const title = requestBody?.title;
    if (typeof title === "string" && /already exists|same title/i.test(reason)) {
      return `A page titled "${title}" already exists in this space (titles are unique per space); pick another title or update that page`;
    }
    return reason;
  }
  function pathSegment(value) {
    return encodeURIComponent(value);
  }

  // crates/nerve-extensions/js/extensions/atlassian/jira/client.ts
  var import_extension_api5 = __toESM(require_extension_api(), 1);
  function jiraSiteUrl(value) {
    return trimTrailingSlashes(value.trim());
  }
  async function jiraRequest(connection, options) {
    const apiRoot = options.api === "agile" ? "/rest/agile/1.0" : "/rest/api/3";
    const url = new URL(`${connection.siteUrl}${apiRoot}${options.path}`);
    for (const [key, value] of Object.entries(options.query ?? {})) {
      if (value === void 0) continue;
      if (Array.isArray(value)) {
        if (value.length > 0) url.searchParams.set(key, value.join(","));
      } else {
        url.searchParams.set(key, String(value));
      }
    }
    return await sendJson(connection, {
      service: "jira",
      url,
      method: options.method,
      body: options.body,
      errorPath: options.path,
      timeoutMs: options.timeoutMs,
      parse: options.parse
    });
  }
  var JIRA_RAW_BASES = ["/rest/api/3/", "/rest/agile/1.0/"];
  async function jiraRawRequest(connection, options) {
    const url = rawRequestUrl(
      connection.siteUrl,
      options.path,
      JIRA_RAW_BASES,
      options.query
    );
    return await sendRaw(connection, {
      service: "jira",
      url,
      method: options.method,
      body: options.body,
      binary: options.binary
    });
  }
  async function jiraMultipartRequest(connection, options) {
    const url = new URL(`${connection.siteUrl}/rest/api/3${options.path}`);
    const response = await send(connection, {
      service: "jira",
      url,
      method: "POST",
      headers: { "X-Atlassian-Token": "nocheck" },
      body: { form: options.parts },
      timeoutMs: TRANSFER_TIMEOUT_MS,
      errorPath: options.path
    });
    return readJson(
      response,
      { service: "jira", method: "POST", path: options.path },
      options.parse
    );
  }
  function filenameFromDisposition(value) {
    if (!value) return void 0;
    const encoded = /filename\*=UTF-8''([^;]+)/i.exec(value)?.[1];
    if (encoded) return decodeURIComponent(encoded);
    return /filename="?([^";]+)"?/i.exec(value)?.[1];
  }
  async function jiraDownloadToArtifact(connection, attachmentId, options) {
    const path = `/attachment/content/${pathSegment2(attachmentId)}`;
    const url = new URL(`${connection.siteUrl}/rest/api/3${path}`);
    url.searchParams.set("redirect", "false");
    const response = await send(connection, {
      service: "jira",
      url,
      response: "artifact",
      artifact: { name: options.name },
      timeoutMs: TRANSFER_TIMEOUT_MS,
      maxBytes: options.maxBytes ?? MAX_STREAMED_FILE_BYTES,
      errorPath: path
    });
    return {
      artifact: response.body,
      contentType: response.headers["content-type"],
      filename: filenameFromDisposition(response.headers["content-disposition"])
    };
  }
  function attachmentTooLarge(id, size) {
    return new import_extension_api5.ExtensionError(
      "BAD_REQUEST",
      `Attachment ${id} is ${(size / 1048576).toFixed(1)} MB; the limit is ${MAX_STREAMED_FILE_BYTES / 1048576} MB.`
    );
  }
  function pathSegment2(value) {
    return encodeURIComponent(value);
  }

  // crates/nerve-extensions/js/extensions/atlassian/shared/session.ts
  var import_extension_api6 = __toESM(require_extension_api(), 1);
  var text = (value) => typeof value === "string" && value.trim() ? value.trim() : void 0;
  var NAMES = { jira: "Jira", confluence: "Confluence" };
  async function selectedAccount(ctx) {
    const account = await ctx.accounts.selected(ACCOUNT_SETTING);
    const site = text(account?.fields.siteUrl);
    const email = text(account?.fields.email);
    return account && site && email ? { ...account, site, email } : void 0;
  }
  var notAvailable = (product) => new import_extension_api6.ExtensionError(
    "BAD_REQUEST",
    `${product}: not available in quick_script. Ask the user to enable ${NAMES[product]} and choose an Atlassian account with a saved API token in Settings → Extensions → Atlassian.`
  );
  function jiraOf(ctx, account) {
    const defaultProjectKey = text(account.fields.defaultProjectKey);
    return {
      ctx,
      siteUrl: jiraSiteUrl(account.site),
      ...defaultProjectKey ? { defaultProjectKey } : {}
    };
  }
  function confluenceOf(ctx, account) {
    const defaultSpaceKey = text(account.fields.defaultSpaceKey);
    return {
      ctx,
      siteUrl: normalizeSiteUrl(account.site),
      ...defaultSpaceKey ? { defaultSpaceKey } : {}
    };
  }
  async function jiraConnection(ctx) {
    const account = await selectedAccount(ctx);
    if (!account) throw notAvailable("jira");
    return jiraOf(ctx, account);
  }
  async function confluenceConnection(ctx) {
    const account = await selectedAccount(ctx);
    if (!account) throw notAvailable("confluence");
    return confluenceOf(ctx, account);
  }
  async function configuredConnections(ctx) {
    const account = await selectedAccount(ctx);
    if (!account) return {};
    return {
      ...ctx.settings.get("jira") === true ? { jira: jiraOf(ctx, account) } : {},
      ...ctx.settings.get("confluence") === true ? { confluence: confluenceOf(ctx, account) } : {}
    };
  }

  // crates/nerve-extensions/js/extensions/atlassian/shared/define-method.ts
  var import_extension_api7 = __toESM(require_extension_api(), 1);
  var BAD_TIME = /time ?logged|time duration|worklog must not be null/i;
  var BAD_TIME_HINT = 'time must look like "1h 30m" (units w, d, h, m; e.g. "2d", "45m").';
  function subject(resource) {
    if (!resource || /^(this )?(Jira|Confluence)\b|^space /.test(resource))
      return void 0;
    return resource.replace(/^issue /, "");
  }
  function tidy(error, resource, path) {
    if (!(error instanceof AtlassianApiError)) return error;
    const reason = error.reason?.trim();
    const message = path.startsWith("worklogs.") && reason && BAD_TIME.test(reason) ? BAD_TIME_HINT : reason || `HTTP ${error.status}`;
    const prefix = subject(resource);
    return new import_extension_api7.ExtensionError(
      error.code,
      prefix ? `${prefix}: ${message}` : message
    );
  }
  function build(definition, parse2) {
    const authorizations = (parsed) => {
      const main = definition.authorize?.(parsed);
      return [
        ...main ? [main] : [],
        ...definition.authorizeAlso?.(parsed) ?? []
      ];
    };
    const resourceOf = (parsed) => definition.resource?.(parsed) ?? definition.authorize?.(parsed)?.summary ?? "";
    return {
      path: definition.path,
      definition: (0, import_extension_api7.method)({
        risk: definition.risk,
        ...definition.riskFromArgs ? { riskFromArgs: true } : {},
        signature: definition.signature,
        parse: parse2,
        authorize: authorizations,
        resource: resourceOf,
        run: async (session, parsed, ctx) => {
          try {
            return await definition.run(parsed, session, ctx);
          } catch (error) {
            throw definition.path === "request" ? error : tidy(error, resourceOf(parsed), definition.path);
          }
        }
      })
    };
  }
  function defineMethod(definition) {
    const name = `${definition.product}.${definition.path}`;
    return build(definition, (args) => {
      if (args.length > 1) {
        throw new Error(
          `${name} takes one argument (${definition.bare ? `a ${definition.bare} string or ` : ""}an options object), got ${args.length}.`
        );
      }
      const [first] = args;
      let options;
      if (first === void 0 || first === null) options = {};
      else if (typeof first === "string" || typeof first === "number") {
        if (!definition.bare) {
          throw new Error(
            `${name} takes an options object: { ${definition.options.join(", ")} }.`
          );
        }
        options = { [definition.bare]: String(first) };
      } else if (typeof first === "object" && !Array.isArray(first)) {
        options = first;
      } else {
        throw new Error(`${name} takes an options object.`);
      }
      const unknown = Object.keys(options).filter(
        (key) => !definition.options.includes(key)
      );
      if (unknown.length > 0) {
        throw new Error(
          `${name} has no option '${unknown[0]}'; valid options: ${definition.options.join(", ")}.`
        );
      }
      return definition.parse(options);
    });
  }
  function definePositionalMethod(definition) {
    const name = `${definition.product}.${definition.path}`;
    return build(definition, (args) => {
      if (args.length > definition.maxArgs) {
        throw new Error(
          `${name} takes at most ${definition.maxArgs} arguments, got ${args.length}.`
        );
      }
      return definition.parse([...args]);
    });
  }
  function methodTable(methods) {
    return Object.fromEntries(
      methods.map(({ path, definition }) => [path, definition])
    );
  }

  // crates/nerve-extensions/js/extensions/atlassian/shared/defaults.ts
  var text2 = (value) => typeof value === "string" && value ? value : void 0;
  var _defaults;
  var _AtlassianSession = class _AtlassianSession {
    constructor(ctx) {
      __publicField(this, "ctx", ctx);
      __privateAdd(this, _defaults);
    }
    static create(ctx) {
      return new _AtlassianSession(ctx);
    }
    defaults() {
      return __privateGet(this, _defaults) ?? __privateSet(this, _defaults, loadDefaults(this.ctx));
    }
  };
  _defaults = new WeakMap();
  var AtlassianSession = _AtlassianSession;
  async function loadDefaults(ctx) {
    const { jira: jiraConnection2, confluence: confluenceConnection2 } = await configuredConnections(ctx);
    const jira = jiraConnection2 && await (async () => {
      const me = await jiraRequest(jiraConnection2, {
        parse: jsonObject,
        path: "/myself"
      });
      return {
        site: jiraConnection2.siteUrl,
        project: jiraConnection2.defaultProjectKey,
        user: {
          accountId: String(me.accountId ?? ""),
          name: text2(me.displayName) ?? "",
          email: text2(me.emailAddress)
        }
      };
    })();
    const confluence = confluenceConnection2 && await (async () => {
      const me = await confluenceRequest(confluenceConnection2, {
        api: "v1",
        parse: jsonObject,
        path: "/user/current"
      });
      return {
        site: confluenceConnection2.siteUrl,
        space: confluenceConnection2.defaultSpaceKey,
        user: {
          accountId: String(me.accountId ?? ""),
          name: text2(me.displayName) ?? text2(me.publicName) ?? "",
          email: text2(me.email)
        }
      };
    })();
    if (!jira && !confluence) {
      throw new import_extension_api8.ExtensionError(
        "BAD_REQUEST",
        "atlassian.defaults: neither Jira nor Confluence is available. Ask the user to enable one and choose an Atlassian account in Settings → Extensions → Atlassian."
      );
    }
    return { ...jira ? { jira } : {}, ...confluence ? { confluence } : {} };
  }
  var atlassianMethods = [
    defineMethod({
      product: "atlassian",
      path: "defaults",
      risk: "external_read",
      options: [],
      signature: "/** Configured sites, default project/space and current user; only configured products appear. Cached per run. */ defaults(): Promise<AtlassianDefaults>",
      parse: () => void 0,
      // Reads both products, so each product's read operation is checked: blocking either blocks this.
      authorize: () => ({
        operation: "jira.projects.list",
        targets: [],
        summary: "defaults"
      }),
      authorizeAlso: () => [
        {
          operation: "confluence.spaces.search",
          targets: [],
          summary: "defaults"
        }
      ],
      resource: () => "Atlassian defaults",
      run: (_parsed, session) => session.defaults()
    })
  ];

  // crates/nerve-extensions/js/extensions/atlassian/shared/connection-check.ts
  var import_extension_api9 = __toESM(require_extension_api(), 1);
  var CHECK_TIMEOUT_MS = 15e3;
  var SERVICES = [
    { id: "jira", label: "Jira" },
    { id: "confluence", label: "Confluence" }
  ];
  async function checkAtlassianConnection(testContext, service) {
    const ctx = testContext;
    try {
      if (service === "jira") {
        await jiraRequest(await jiraConnection(ctx), {
          path: "/myself",
          timeoutMs: CHECK_TIMEOUT_MS
        });
      } else {
        await confluenceRequest(await confluenceConnection(ctx), {
          // The current-user endpoint exists only in the v1 REST API.
          api: "v1",
          path: "/user/current",
          timeoutMs: CHECK_TIMEOUT_MS
        });
      }
      return { status: "verified" };
    } catch (error) {
      if (error instanceof import_extension_api9.ExtensionError) {
        return {
          status: atlassianStatusForErrorCode(error.code) ?? "unreachable",
          message: error.fix ? `${error.message} ${error.fix}` : error.message
        };
      }
      const label = service === "jira" ? "Jira" : "Confluence";
      return {
        status: "unreachable",
        message: error instanceof Error && (error.name === "TimeoutError" || error.name === "AbortError") ? `${label} did not respond in time.` : `Could not reach ${label}.`
      };
    }
  }
  function atlassianStatusForErrorCode(code) {
    if (code === "UNAUTHORIZED") return "rejected";
    if (code === "FORBIDDEN") return "restricted";
    if (code === "NOT_FOUND") return "unavailable";
    return void 0;
  }
  var field = (value) => typeof value === "string" ? value : "";
  async function testAtlassianAccount(account, ctx, check = checkAtlassianConnection) {
    if (!field(account.fields.siteUrl) || !field(account.fields.email))
      throw new import_extension_api9.ExtensionError(
        "BAD_REQUEST",
        "Add the site URL and email before testing this account."
      );
    const results = await Promise.all(
      SERVICES.map(async (service) => ({
        label: service.label,
        outcome: await check(ctx, service.id)
      }))
    );
    const problems = results.filter(
      ({ outcome }) => outcome.status !== "verified"
    );
    const message = problems.map(
      ({ label, outcome }) => `${label}: ${outcome.message ?? outcome.status}`
    ).join("\n");
    const has = (status2) => results.some(({ outcome }) => outcome.status === status2);
    const status = has("rejected") ? "rejected" : has("unreachable") ? "unreachable" : has("verified") ? "verified" : results[0]?.outcome.status ?? "unreachable";
    return status === "verified" ? { ok: true, ...message ? { message } : {} } : { ok: false, message, reason: status };
  }

  // crates/nerve-extensions/js/extensions/atlassian/confluence/format.ts
  var CONFLUENCE_TEXT_FIELD_MAX_CHARS = 300;
  function summarizeConfluenceSpace(value) {
    const record5 = asRecord(value);
    if (!record5) return void 0;
    const id = stringField(record5.id);
    if (!id) return void 0;
    const homepage = asRecord(record5.homepage);
    return compactRecord({
      id,
      key: truncateField(stringField(record5.key)),
      name: truncateField(stringField(record5.name)),
      type: truncateField(stringField(record5.type)),
      status: truncateField(stringField(record5.status)),
      homepageId: stringField(record5.homepageId) ?? stringField(homepage?.id)
    });
  }
  function valuesFromConfluenceList(value) {
    if (Array.isArray(value)) return value;
    const record5 = asRecord(value);
    if (!record5) return [];
    if (Array.isArray(record5.results)) return record5.results;
    if (Array.isArray(record5.values)) return record5.values;
    return [];
  }
  function pageWebUrl(siteUrl, page) {
    const record5 = asRecord(page);
    const source = asRecord(record5?.content) ?? record5;
    const links = asRecord(source?.links) ?? asRecord(source?._links);
    const webui = stringField(links?.webui);
    if (!webui) return void 0;
    if (/^https?:\/\//i.test(webui)) return webui;
    const baseUrl = trimTrailingSlashes(siteUrl).replace(/\/wiki$/i, "");
    const path = webui.startsWith("/") ? webui : `/${webui}`;
    const wikiPath = path === "/wiki" || path.startsWith("/wiki/") ? path : `/wiki${path}`;
    return `${baseUrl}${wikiPath}`;
  }
  function truncateField(value) {
    if (value === void 0) return void 0;
    return value.length > CONFLUENCE_TEXT_FIELD_MAX_CHARS ? `${value.slice(0, CONFLUENCE_TEXT_FIELD_MAX_CHARS - 1)}…` : value;
  }
  function stringField(value) {
    return typeof value === "string" && value.length > 0 ? value : void 0;
  }
  function asRecord(value) {
    return value && typeof value === "object" && !Array.isArray(value) ? value : void 0;
  }
  function compactRecord(record5) {
    return Object.fromEntries(
      Object.entries(record5).filter(([, value]) => value !== void 0)
    );
  }

  // crates/nerve-extensions/js/extensions/atlassian/confluence/session.ts
  var _spaceKeys;
  var _ConfluenceSession = class _ConfluenceSession {
    constructor(ctx, connection) {
      __publicField(this, "ctx", ctx);
      __publicField(this, "connection", connection);
      __privateAdd(this, _spaceKeys, /* @__PURE__ */ new Map());
    }
    static async create(ctx) {
      return new _ConfluenceSession(ctx, await confluenceConnection(ctx));
    }
    /** Space keys by id, fetched lazily and cached per script run. */
    async spaceKeys(ids) {
      const missing = ids.filter((id) => !__privateGet(this, _spaceKeys).has(id));
      if (missing.length > 0) {
        const response = await confluenceRequest(this.connection, {
          parse: jsonObject,
          path: "/spaces",
          query: { ids: missing, limit: 250 }
        }).catch(orWhenUnsupported(() => ({})));
        for (const raw of valuesFromConfluenceList(response)) {
          const space = raw;
          if (space.id !== void 0 && typeof space.key === "string") {
            __privateGet(this, _spaceKeys).set(String(space.id), space.key);
          }
        }
      }
      return __privateGet(this, _spaceKeys);
    }
  };
  _spaceKeys = new WeakMap();
  var ConfluenceSession = _ConfluenceSession;

  // crates/nerve-extensions/js/extensions/atlassian/confluence/storage-markdown.ts
  var import_node_html_markdown = __toESM(require_dist2(), 1);
  var utf8Length = (text7) => new TextEncoder().encode(text7).length;
  var STORAGE_MARKDOWN_MAX_INPUT_BYTES = 8 * 1024 * 1024;
  var STORAGE_MARKDOWN_MAX_OUTPUT_BYTES = 8 * 1024 * 1024;
  var MACRO_TOKEN = /<!\[CDATA\[[\s\S]*?\]\]>|<ac:structured-macro\b((?:"[^"]*"|'[^']*'|[^>"'])*)>|<\/ac:structured-macro\s*>/gi;
  var PANEL_LABELS = {
    info: "Info",
    note: "Note",
    tip: "Tip",
    warning: "Warning",
    success: "Success",
    error: "Error",
    panel: "Panel"
  };
  var DECORATIVE_MACROS = /* @__PURE__ */ new Set(["toc", "children", "anchor", "pagetree"]);
  var stashed = [];
  function stash(text7) {
    stashed.push(text7);
    return `${stashed.length - 1}`;
  }
  function unstash(markdown) {
    return markdown.replaceAll(
      /\uE000(\d+)\uE001/g,
      (_m, index) => stashed[Number(index)] ?? ""
    );
  }
  var attr = (source, name) => {
    const match = new RegExp(`${name}\\s*=\\s*(?:"([^"]*)"|'([^']*)')`, "i").exec(
      source
    );
    return match ? match[1] ?? match[2] : void 0;
  };
  function convertMacros(value) {
    let out = "";
    let cursor = 0;
    let depth = 0;
    let start = -1;
    let attrs = "";
    let bodyStart = 0;
    for (const token of value.matchAll(MACRO_TOKEN)) {
      const text7 = token[0];
      const index = token.index;
      if (text7.startsWith("<![CDATA[")) continue;
      if (text7.startsWith("</")) {
        if (depth === 0) continue;
        depth -= 1;
        if (depth === 0) {
          out += renderMacro(attrs, value.slice(bodyStart, index));
          cursor = index + text7.length;
        }
        continue;
      }
      const selfClosing = token[1]?.trimEnd().endsWith("/") === true;
      if (depth === 0) {
        out += value.slice(cursor, index);
        cursor = index;
        if (selfClosing) {
          out += renderMacro(token[1] ?? "", "");
          cursor = index + text7.length;
          continue;
        }
        start = index;
        attrs = token[1] ?? "";
        bodyStart = index + text7.length;
        depth = 1;
      } else if (!selfClosing) {
        depth += 1;
      }
    }
    return out + value.slice(depth > 0 && start >= 0 ? start : cursor);
  }
  function renderMacro(attrs, rawInner) {
    const name = /ac:name\s*=\s*(?:"([^"]*)"|'([^']*)')/i.exec(attrs);
    const macroName2 = (name?.[1] ?? name?.[2] ?? "").trim().toLowerCase();
    const inner = convertMacros(rawInner);
    const params = /* @__PURE__ */ new Map();
    for (const match of inner.matchAll(
      /<ac:parameter\b[^>]*?ac:name\s*=\s*(?:"([^"]*)"|'([^']*)')[^>]*>([\s\S]*?)<\/ac:parameter>/gi
    )) {
      const key = (match[1] ?? match[2] ?? "").toLowerCase();
      const inner2 = match[3] ?? "";
      const reference = /<ri:(?:attachment|page)\b([^>]*)>/i.exec(inner2)?.[1];
      const value = textOf(inner2).trim() || (reference ? attr(reference, "ri:filename") ?? attr(reference, "ri:content-title") ?? "" : "");
      if (!params.has(key)) params.set(key, value);
    }
    const rich = /<ac:rich-text-body\b[^>]*>([\s\S]*)<\/ac:rich-text-body>/i.exec(
      inner
    )?.[1];
    const plain = /<ac:plain-text-body\b[^>]*>([\s\S]*?)<\/ac:plain-text-body>/i.exec(
      inner
    )?.[1];
    const plainText2 = plain === void 0 ? void 0 : unwrapCdata(plain);
    const title = params.get("title")?.trim();
    if (macroName2 === "code") {
      const language = params.get("language")?.trim();
      const cls = language && /^[\w+#.-]+$/.test(language) ? ` class="language-${language}"` : "";
      return `<pre><code${cls}>${escapeHtml(plainText2 ?? "")}</code></pre>`;
    }
    if (macroName2 === "status") {
      const label = title || params.get("colour") || params.get("color") || "status";
      return `<span>${stash(`[${label}]`)}</span>`;
    }
    if (macroName2 in PANEL_LABELS) {
      const label = PANEL_LABELS[macroName2];
      const heading = title ? `${label}: ${title}` : `${label}:`;
      return panelHtml(heading, rich ?? "");
    }
    if (macroName2 === "expand") {
      return `<p><strong>${escapeHtml(title || "Details")}</strong></p>${rich ?? ""}`;
    }
    if (macroName2 === "jira") {
      const key = params.get("key")?.trim();
      if (key) return `<span>${escapeHtml(key)}</span>`;
      const jql = params.get("jqlquery")?.trim();
      if (jql) return `<span>Jira issues: <code>${escapeHtml(jql)}</code></span>`;
      return "<span>[macro: jira]</span>";
    }
    if (DECORATIVE_MACROS.has(macroName2)) return "";
    if (rich !== void 0 && rich.trim()) return rich;
    if (plainText2?.trim())
      return `<pre><code>${escapeHtml(plainText2)}</code></pre>`;
    const detail = ["diagramname", "name", "title", "filename", "key"].map((key) => params.get(key)?.trim()).find(Boolean);
    const placeholder = `[${macroName2 || "unknown"} macro${detail ? `: ${detail}` : ""}]`;
    return `<span>${stash(placeholder)}</span>`;
  }
  function panelHtml(heading, body) {
    const label = `<strong>${escapeHtml(heading)}</strong>`;
    const merged = /^\s*<p>/i.test(body) ? body.replace(/^\s*<p>/i, `<p>${label} `) : `<p>${label}</p>${body}`;
    return `<blockquote>${merged}</blockquote>`;
  }
  function unwrapCdata(value) {
    return value.replaceAll(
      /<!\[CDATA\[([\s\S]*?)\]\]>/g,
      (_m, text7) => text7
    );
  }
  var TEXT_ENTITIES = {
    "&amp;": "&",
    "&lt;": "<",
    "&gt;": ">",
    "&quot;": '"',
    "&#39;": "'"
  };
  function textOf(value) {
    let text7 = unwrapCdata(value);
    for (let previous = ""; previous !== text7; ) {
      previous = text7;
      text7 = text7.replaceAll(/<[^>]*>/g, "");
    }
    return text7.replaceAll(
      /&(?:amp|lt|gt|quot|#39);/g,
      (entity) => TEXT_ENTITIES[entity]
    );
  }
  var linkLabel = (inner) => textOf(
    /<ac:(?:plain-text-link-body|link-body)\b[^>]*>([\s\S]*?)<\/ac:(?:plain-text-link-body|link-body)>/i.exec(
      inner
    )?.[1] ?? ""
  ).trim() || void 0;
  function renderLink(attrs, inner) {
    const user = /<ri:user\b([^>]*)>/i.exec(inner)?.[1];
    if (user !== void 0) {
      const who = attr(user, "ri:account-id") ?? attr(user, "ri:userkey") ?? attr(user, "ri:username") ?? "user";
      return stash(`@{${who}}`);
    }
    const label = linkLabel(inner);
    const anchor = attr(attrs, "ac:anchor");
    const page = /<ri:page\b([^>]*)>/i.exec(inner)?.[1];
    if (page !== void 0) {
      const title = attr(page, "ri:content-title") ?? "";
      return stash(
        `[${label ?? title}](page:${title.replaceAll(" ", "%20")}${anchor ? `#${anchor}` : ""})`
      );
    }
    const file = /<ri:attachment\b([^>]*)>/i.exec(inner)?.[1];
    if (file !== void 0) {
      const name = attr(file, "ri:filename") ?? "";
      return stash(
        `[${label ?? name}](attachment:${name.replaceAll(" ", "%20")})`
      );
    }
    if (anchor) return stash(`[${label ?? anchor}](#${anchor})`);
    return escapeHtml(label ?? "");
  }
  function renderAdf(inner) {
    const body = inner.replace(
      /<ac:adf-fallback\b[\s\S]*<\/ac:adf-fallback>/i,
      ""
    );
    const type = /<ac:adf-node\b[^>]*\btype="([^"]*)"/i.exec(body)?.[1] ?? "";
    if (type === "decision-list") {
      const items = [
        ...body.matchAll(
          /<ac:adf-node\b[^>]*\btype="decision-item"[^>]*>([\s\S]*?)<\/ac:adf-node>/gi
        )
      ].map((m) => {
        const state = /<ac:adf-attribute\b[^>]*\bkey="state"[^>]*>([^<]*)</i.exec(m[1])?.[1].trim().toUpperCase();
        const text7 = /<ac:adf-content\b[^>]*>([\s\S]*?)<\/ac:adf-content>/i.exec(
          m[1]
        )?.[1] ?? "";
        return `<li>${stash(state === "UNDECIDED" ? "[undecided] " : "[decided] ")}${text7}</li>`;
      });
      return `<ul>${items.join("")}</ul>`;
    }
    if (type === "panel") {
      const content = /<ac:adf-content\b[^>]*>([\s\S]*)<\/ac:adf-content>/i.exec(body)?.[1] ?? "";
      return panelHtml("Panel:", content);
    }
    return `<span>${stash(`[${type || "adf"} block]`)}</span>`;
  }
  function prepareConfluenceStorage(value) {
    const renderTask = (task) => {
      const done = /<ac:task-status>\s*complete\s*<\/ac:task-status>/i.test(task);
      const text7 = /<ac:task-body\b[^>]*>([\s\S]*?)<\/ac:task-body>/i.exec(task)?.[1] ?? "";
      return `<li>${stash(done ? "[x] " : "[ ] ")}${text7}</li>`;
    };
    return convertMacros(value).replaceAll(
      /<ac:adf-extension\b[^>]*>([\s\S]*?)<\/ac:adf-extension>/gi,
      (_m, inner) => renderAdf(inner)
    ).replaceAll(
      /<ac:task-list\b[^>]*>([\s\S]*?)<\/ac:task-list>/gi,
      (_m, inner) => `<ul>${[...inner.matchAll(/<ac:task\b[^>]*>[\s\S]*?<\/ac:task>/gi)].map((t) => renderTask(t[0])).join("")}</ul>`
    ).replaceAll(
      /<ac:link\b([^>]*)>([\s\S]*?)<\/ac:link>/gi,
      (_m, attrs, inner) => renderLink(attrs, inner)
    ).replaceAll(
      /<time\b[^>]*?datetime\s*=\s*"([^"]*)"[^>]*?(?:\/>|>\s*<\/time>)/gi,
      (_m, date) => escapeHtml(date)
    ).replaceAll(
      /<ac:emoticon\b([^>]*)\/?>/gi,
      (_m, attrs) => escapeHtml(
        attr(attrs, "ac:emoji-fallback") ?? `:${attr(attrs, "ac:name") ?? "emoji"}:`
      )
    ).replaceAll(
      /<ac:image\b([^>]*)>([\s\S]*?)<\/ac:image>/gi,
      (_m, attrs, inner) => {
        const file = /<ri:attachment\b([^>]*)>/i.exec(inner)?.[1];
        const link = /<ri:url\b([^>]*)>/i.exec(inner)?.[1];
        const target2 = file && attr(file, "ri:filename") || link && attr(link, "ri:value") || "";
        const alt = attr(attrs, "ac:alt") ?? target2;
        return `<p>${stash(`![${alt.replaceAll("]", "\\]")}](${target2.replaceAll(" ", "%20")})`)}</p>`;
      }
    ).replaceAll(
      /<ri:attachment\b[^>]*ri:filename=["']([^"']+)["'][^>]*\/?>(?:<\/ri:attachment>)?/gi,
      (_match, filename) => `<code>${escapeHtml(filename)}</code>`
    ).replaceAll(
      /<ac:plain-text-body><!\[CDATA\[([\s\S]*?)\]\]><\/ac:plain-text-body>/gi,
      (_match, text7) => `<pre><code>${escapeHtml(text7)}</code></pre>`
    ).replaceAll(/<ac:parameter\b[^>]*>[\s\S]*?<\/ac:parameter>/gi, "");
  }
  function escapeHtml(value) {
    return value.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");
  }
  var CONVERTER_OPTIONS = {
    bulletMarker: "-",
    codeBlockStyle: "fenced",
    emDelimiter: "*",
    strongDelimiter: "**"
  };
  function confluenceStorageToMarkdown(storage) {
    if (utf8Length(storage) > STORAGE_MARKDOWN_MAX_INPUT_BYTES)
      throw new Error("Page body exceeds the 8 MiB conversion limit.");
    stashed = [];
    try {
      const converter = new import_node_html_markdown.NodeHtmlMarkdown(CONVERTER_OPTIONS);
      const markdown = unstash(
        converter.translate(prepareConfluenceStorage(storage))
      ).trim();
      if (utf8Length(markdown) > STORAGE_MARKDOWN_MAX_OUTPUT_BYTES)
        throw new Error("Converted Markdown exceeds the 8 MiB output limit.");
      return markdown;
    } finally {
      stashed = [];
    }
  }

  // crates/nerve-extensions/js/extensions/atlassian/confluence/page-read.ts
  async function userNames(session, ids) {
    const response = await confluenceRequest(session.connection, {
      parse: jsonObject,
      method: "POST",
      path: "/users-bulk",
      body: { accountIds: ids.slice(0, 100) }
    }).catch(orWhenUnsupported(() => ({})));
    const names = /* @__PURE__ */ new Map();
    for (const raw of valuesFromConfluenceList(response)) {
      const user = raw;
      const name = user.displayName ?? user.publicName;
      if (typeof user.accountId === "string" && typeof name === "string") {
        names.set(user.accountId, name);
      }
    }
    return names;
  }
  async function pageMarkdown(session, storage) {
    const markdown = confluenceStorageToMarkdown(storage);
    const ids = [
      ...new Set([...markdown.matchAll(/@\{([^}\s]+)\}/g)].map((m) => m[1]))
    ];
    const names = ids.length > 0 ? await userNames(session, ids) : /* @__PURE__ */ new Map();
    return markdown.replaceAll(
      /@\{([^}\s]+)\}/g,
      (_m, id) => `@${names.get(id) ?? id}`
    );
  }

  // crates/nerve-extensions/js/extensions/atlassian/confluence/space-resolution.ts
  var import_extension_api10 = __toESM(require_extension_api(), 1);
  var SpaceNotFoundError = class extends import_extension_api10.ExtensionError {
    constructor(message) {
      super("NOT_FOUND", message);
      this.name = "SpaceNotFoundError";
    }
  };
  async function resolveSpaceId(connection, options) {
    if (options.spaceId)
      return { spaceId: options.spaceId, spaceKey: options.spaceKey };
    const spaceKey = options.spaceKey ?? connection.defaultSpaceKey;
    if (!spaceKey) {
      throw new import_extension_api10.ExtensionError(
        "BAD_REQUEST",
        "space_id or space_key is required because no default Confluence space key is configured."
      );
    }
    const response = await confluenceRequest(connection, {
      path: "/spaces",
      query: { keys: [spaceKey], limit: 1 }
    });
    const spaces = valuesFromConfluenceList(response).flatMap((space) => {
      const summary = summarizeConfluenceSpace(space);
      return summary ? [summary] : [];
    });
    const match = spaces.find((space) => space.key === spaceKey) ?? spaces[0];
    if (!match) {
      throw new SpaceNotFoundError(
        `No Confluence space matched key "${spaceKey}".`
      );
    }
    return { spaceId: match.id, spaceKey: match.key ?? spaceKey };
  }

  // crates/nerve-extensions/js/extensions/atlassian/confluence/spaces.ts
  var MAX_SPACE_PAGES = 10;
  async function listSpaces(session, needle = "") {
    const connection = session.connection;
    const lowered = needle.toLowerCase();
    const spaces = [];
    let cursor;
    for (let page = 0; page < MAX_SPACE_PAGES; page++) {
      const response = await confluenceRequest(connection, {
        parse: jsonObject,
        path: "/spaces",
        query: { limit: 250, cursor }
      });
      for (const raw of valuesFromConfluenceList(response)) {
        const space = raw;
        const key = String(space.key ?? "");
        const name = String(space.name ?? "");
        if (lowered && !key.toLowerCase().includes(lowered) && !name.toLowerCase().includes(lowered)) {
          continue;
        }
        spaces.push({ id: String(space.id ?? ""), key, name, type: space.type });
      }
      const next = response._links?.next;
      cursor = typeof next === "string" ? new URL(next, "https://example.invalid").searchParams.get(
        "cursor"
      ) ?? void 0 : void 0;
      if (!cursor) break;
    }
    return spaces;
  }
  async function resolveSpace(session, space) {
    const connection = session.connection;
    try {
      return await resolveSpaceId(connection, {
        spaceKey: space
      });
    } catch (error) {
      if (space && error instanceof SpaceNotFoundError) {
        const all = await listSpaces(session);
        const close = closeMatches(
          space,
          all.flatMap((entry) => [entry.key, entry.name])
        ).map(
          (match) => all.find((s) => s.key === match || s.name === match).key
        );
        throw new Error(
          `No Confluence space with key "${space}".${close.length ? ` Did you mean: ${[...new Set(close)].join(", ")}?` : ""} Use confluence.spaces.search({ query }) to find space keys.`,
          { cause: error }
        );
      }
      throw error;
    }
  }

  // crates/nerve-extensions/js/extensions/atlassian/shared/attachments.ts
  function parseAttachmentSpec(raw) {
    if (typeof raw === "string") return { file: raw };
    if (!raw || typeof raw !== "object" || Array.isArray(raw)) {
      throw new Error(
        "an attachment is a file handle or { file, filename?, comment? }."
      );
    }
    const { file, filename, comment, ...rest } = raw;
    const unknown = Object.keys(rest)[0];
    if (unknown) {
      throw new Error(
        `attachment has no option '${unknown}'; valid options: file, filename, comment.`
      );
    }
    if (typeof file !== "string" || !file.trim()) {
      throw new Error(
        "attachment.file must be a file handle (`artifact:<name>` or a workspace path)."
      );
    }
    return {
      file,
      filename: typeof filename === "string" && filename.trim() ? filename : void 0,
      comment: typeof comment === "string" && comment.trim() ? comment : void 0
    };
  }
  function attachmentReadAuthorizations(specs) {
    return specs.flatMap(
      ({ file }) => file.startsWith("artifact:") ? [] : [{ toolName: "read", args: { path: file }, summary: file }]
    );
  }
  var ATTACHMENT_TOO_LARGE_HINT = "Split or compress it.";
  async function loadAttachments(specs, session) {
    const loaded = [];
    for (const spec of specs) loaded.push(await loadAttachment(spec, session));
    return loaded;
  }
  async function loadAttachment(spec, session) {
    const info = await session.ctx.artifacts.info(spec.file).catch((error) => {
      if (error instanceof Error && /the limit is/.test(error.message))
        error.message = `${error.message.replace(/ Process it with .*$/, "")} ${ATTACHMENT_TOO_LARGE_HINT}`;
      throw error;
    });
    const filename = spec.filename ?? info.name;
    if (/\.svg$/i.test(filename) || info.mediaType === "image/svg+xml") {
      throw new Error(
        `SVG attachments are not supported (Confluence does not render them reliably): "${filename}". Render diagrams as PNG with diagram.render() or provide a PNG/JPEG.`
      );
    }
    return {
      handle: spec.file,
      size: info.bytes,
      filename,
      mediaType: mediaTypeFor(filename),
      ...info.width && info.height ? { width: info.width, height: info.height } : {}
    };
  }
  async function uploadAttachment(session, pageId, file, comment) {
    const data = await confluenceAttachmentRequest(session.connection, {
      parse: anyJson,
      method: "PUT",
      pageId,
      parts: [
        {
          name: "file",
          filename: file.filename,
          mediaType: file.mediaType,
          data: { handle: file.handle }
        },
        { name: "minorEdit", value: "true" },
        ...comment ? [{ name: "comment", value: comment }] : []
      ]
    });
    const raw = valuesFromConfluenceList(data)[0] ?? data;
    return {
      id: String(raw.id ?? ""),
      filename: typeof raw.title === "string" ? raw.title : file.filename,
      mediaType: typeof raw.extensions?.mediaType === "string" ? raw.extensions.mediaType : file.mediaType,
      size: typeof raw.extensions?.fileSize === "number" ? raw.extensions.fileSize : file.size,
      ...typeof raw.version?.number === "number" ? { version: raw.version.number } : {},
      ...file.width ? { width: file.width, height: file.height } : {}
    };
  }

  // nerve:path
  function extname(path) {
    const name = path.slice(path.lastIndexOf("/") + 1);
    const dot = name.lastIndexOf(".");
    return dot > 0 && name !== ".." ? name.slice(dot) : "";
  }

  // crates/nerve-extensions/js/extensions/atlassian/shared/files.ts
  function artifactNameFor(filename, fallback2 = "attachment") {
    if (isArtifactName(filename)) return filename;
    const extension = extname(filename).replace(/[^\p{L}\p{N}.]/gu, "");
    const stem = filename.slice(0, filename.length - extname(filename).length).replace(/[^\p{L}\p{N} ._-]+/gu, "_").replace(/^[. _-]+/, "").trimEnd();
    const kept = extension.slice(-20);
    const name = `${stem.slice(0, 128 - kept.length)}${kept}`.trimEnd();
    return isArtifactName(name) ? name : fallback2;
  }

  // crates/nerve-extensions/js/extensions/atlassian/shared/args.ts
  function nonEmptyString2(value, name) {
    const text7 = typeof value === "number" ? String(value) : typeof value === "string" ? value.trim() : "";
    if (!text7) throw new Error(`${name} must be a non-empty string.`);
    return text7;
  }
  function optionalText(value) {
    return typeof value === "string" && value.trim() ? value : void 0;
  }
  function clampInt(value, fallback2, min, max) {
    if (typeof value !== "number" || !Number.isFinite(value)) return fallback2;
    return Math.min(max, Math.max(min, Math.floor(value)));
  }

  // crates/nerve-extensions/js/extensions/atlassian/shared/targets.ts
  var target = (system, type, id) => `${system}:${type}/${String(id)}`;
  var jiraProject = (key) => target("jira", "project", key);
  var jiraIssue = (key) => target("jira", "issue", key);
  var jiraSprint = (id) => target("jira", "sprint", id);
  var jiraBoard = (id) => target("jira", "board", id);
  var jiraAttachment = (id) => target("jira", "attachment", id);
  var confluenceSpace = (key) => target("confluence", "space", key);
  var confluencePage = (id) => target("confluence", "page", id);
  var confluenceAttachment = (id) => target("confluence", "attachment", id);
  var confluenceComment = (id) => target("confluence", "comment", id);
  var rawRequest = (system, call) => target(system, "request", call);

  // crates/nerve-extensions/js/extensions/atlassian/confluence/attachments.ts
  var confluenceAttachmentMethods = [
    defineMethod({
      product: "confluence",
      path: "attachments.download",
      risk: "external_read",
      bare: "id",
      options: ["id", "page", "filename"],
      signature: "/** By attachment id, or by page id and exact filename. Max 100 MB. */ download(options: string | { id: string } | { page: string; filename: string }): Promise<FileHandle>",
      parse: (options) => {
        if (options.id !== void 0) {
          return { id: nonEmptyString2(options.id, "id") };
        }
        if (options.page === void 0) {
          throw new Error("Provide id, or page and filename.");
        }
        return {
          page: nonEmptyString2(options.page, "page"),
          filename: nonEmptyString2(options.filename, "filename")
        };
      },
      authorize: (target2) => ({
        targets: [
          "id" in target2 ? confluenceAttachment(target2.id) : confluencePage(target2.page)
        ],
        summary: "id" in target2 ? `attachment ${target2.id}` : `${target2.page}/${target2.filename}`
      }),
      resource: (target2) => "id" in target2 ? `attachment ${target2.id}` : `page ${target2.page}`,
      async run(target2, session) {
        const connection = session.connection;
        let found;
        if ("id" in target2) {
          found = await confluenceRequest(connection, {
            parse: jsonObject,
            path: `/attachments/${pathSegment2(target2.id)}`
          });
        } else {
          const response = await confluenceRequest(connection, {
            parse: jsonObject,
            path: `/pages/${pathSegment2(target2.page)}/attachments`,
            query: { limit: 250 }
          });
          const all = valuesFromConfluenceList(response);
          found = all.find((item) => item.title === target2.filename);
          if (!found) {
            const names = all.map((item) => String(item.title)).slice(0, 25);
            throw codedError(
              "NOT_FOUND",
              `Page ${target2.page} has no attachment "${target2.filename}". Attachments: ${names.join(", ") || "(none)"}.`
            );
          }
        }
        if (typeof found.downloadLink !== "string") {
          throw codedError("NOT_FOUND", "Attachment has no download link.");
        }
        const title = typeof found.title === "string" ? found.title : "attachment";
        const filename = artifactNameFor(title);
        const extension = extname(filename);
        const name = await session.ctx.artifacts.freshName(
          filename.slice(0, filename.length - extension.length),
          extension
        );
        return (await confluenceDownloadToArtifact(connection, found.downloadLink, {
          name
        })).handle;
      }
    })
  ];

  // crates/nerve-extensions/js/extensions/atlassian/confluence/storage-xml.ts
  var StorageXmlError = class extends Error {
    constructor(message) {
      super(message);
      this.name = "StorageXmlError";
    }
  };
  var BARE_AMPERSAND = /&(?!(?:[a-zA-Z][a-zA-Z0-9]*|#\d+|#x[0-9a-fA-F]+);)/;
  var ATTRIBUTE = /\s+([\w:.-]+)\s*=\s*("[^"]*"|'[^']*')/y;
  function parseStorage(xml) {
    const root = {
      kind: "element",
      name: "#root",
      attrs: "",
      selfClosing: false,
      children: [],
      line: 1
    };
    const stack = [root];
    const lineAt = (index) => {
      let line = 1;
      for (let i2 = 0; i2 < index; i2++) if (xml.charCodeAt(i2) === 10) line++;
      return line;
    };
    const fail = (message, index) => {
      throw new StorageXmlError(`${message} (line ${lineAt(index)})`);
    };
    let i = 0;
    while (i < xml.length) {
      const next = xml.indexOf("<", i);
      const textEnd = next < 0 ? xml.length : next;
      if (textEnd > i) {
        const value = xml.slice(i, textEnd);
        const bare = BARE_AMPERSAND.exec(value);
        if (bare) {
          fail(
            `Bare '&' in text near "${value.slice(Math.max(0, bare.index - 10), bare.index + 12).trim()}"; write &amp;`,
            i + bare.index
          );
        }
        stack.at(-1).children.push({ kind: "text", value });
      }
      if (next < 0) break;
      i = next;
      if (xml.startsWith("<!--", i)) {
        const end = xml.indexOf("-->", i + 4);
        if (end < 0) fail("Unterminated comment", i);
        stack.at(-1).children.push({ kind: "raw", value: xml.slice(i, end + 3) });
        i = end + 3;
        continue;
      }
      if (xml.startsWith("<![CDATA[", i)) {
        const end = xml.indexOf("]]>", i + 9);
        if (end < 0) fail("Unterminated CDATA section", i);
        stack.at(-1).children.push({ kind: "raw", value: xml.slice(i, end + 3) });
        i = end + 3;
        continue;
      }
      if (xml.startsWith("<?", i)) {
        const end = xml.indexOf("?>", i + 2);
        if (end < 0) fail("Unterminated processing instruction", i);
        stack.at(-1).children.push({ kind: "raw", value: xml.slice(i, end + 2) });
        i = end + 2;
        continue;
      }
      let j = i + 1;
      let quote = "";
      for (; j < xml.length; j++) {
        const ch = xml[j];
        if (quote) {
          if (ch === quote) quote = "";
        } else if (ch === '"' || ch === "'") quote = ch;
        else if (ch === ">") break;
      }
      if (j >= xml.length) fail("Unterminated tag", i);
      const inner = xml.slice(i + 1, j);
      const line = lineAt(i);
      if (inner.startsWith("/")) {
        const name2 = inner.slice(1).trim();
        const open = stack.length > 1 ? stack.pop() : void 0;
        if (!open) {
          fail(`Unexpected closing tag </${name2}> with nothing open`, i);
        } else if (open.name !== name2) {
          throw new StorageXmlError(
            `Closing tag </${name2}> at line ${line} does not match <${open.name}> opened at line ${open.line}`
          );
        }
        i = j + 1;
        continue;
      }
      const match = /^([\w:.-]+)([\s\S]*?)(\/?)$/.exec(inner);
      if (!match) fail(`Malformed tag <${inner.slice(0, 30)}`, i);
      const [, name = "", attrs = "", selfClose = ""] = match;
      validateAttributes(name, attrs, line);
      const element = {
        kind: "element",
        name,
        attrs,
        selfClosing: selfClose === "/",
        children: [],
        line
      };
      stack.at(-1).children.push(element);
      if (!element.selfClosing) stack.push(element);
      i = j + 1;
    }
    if (stack.length > 1) {
      const open = stack.at(-1);
      throw new StorageXmlError(
        `<${open.name}> opened at line ${open.line} is never closed`
      );
    }
    return root;
  }
  function validateAttributes(name, raw, line) {
    const seen = /* @__PURE__ */ new Set();
    ATTRIBUTE.lastIndex = 0;
    let consumed = 0;
    while (consumed < raw.length) {
      ATTRIBUTE.lastIndex = consumed;
      const match = ATTRIBUTE.exec(raw);
      if (!match) {
        if (raw.slice(consumed).trim() === "") return;
        throw new StorageXmlError(
          `Malformed attribute on <${name}> at line ${line}: ${raw.slice(consumed).trim().slice(0, 40)} (values must be quoted)`
        );
      }
      const attribute = match[1];
      if (seen.has(attribute)) {
        throw new StorageXmlError(
          `Duplicate attribute ${attribute} on <${name}> at line ${line}`
        );
      }
      seen.add(attribute);
      const value = match[2].slice(1, -1);
      if (value.includes("<") || BARE_AMPERSAND.test(value)) {
        throw new StorageXmlError(
          `Attribute ${attribute} on <${name}> at line ${line} contains an unescaped '<' or '&'`
        );
      }
      consumed = ATTRIBUTE.lastIndex;
    }
  }
  function assertWellFormedStorage(xml) {
    parseStorage(xml);
  }
  function serializeNode(node) {
    if (node.kind === "text" || node.kind === "raw") return node.value;
    if (node.name === "#root") return node.children.map(serializeNode).join("");
    if (node.selfClosing && node.children.length === 0) {
      return `<${node.name}${node.attrs}/>`;
    }
    return `<${node.name}${node.attrs}>${node.children.map(serializeNode).join("")}</${node.name}>`;
  }
  function getAttr(element, name) {
    const match = new RegExp(
      `\\s${escapeRegExp(name)}\\s*=\\s*(?:"([^"]*)"|'([^']*)')`
    ).exec(element.attrs);
    return match ? match[1] ?? match[2] : void 0;
  }
  function setAttr(element, name, value) {
    const pattern = new RegExp(
      `\\s${escapeRegExp(name)}\\s*=\\s*(?:"[^"]*"|'[^']*')`
    );
    const replacement = ` ${name}="${value}"`;
    element.attrs = pattern.test(element.attrs) ? element.attrs.replace(pattern, replacement) : element.attrs + replacement;
  }
  function removeAttr(element, name) {
    element.attrs = element.attrs.replace(
      new RegExp(`\\s${escapeRegExp(name)}\\s*=\\s*(?:"[^"]*"|'[^']*')`),
      ""
    );
  }
  function escapeRegExp(value) {
    return value.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
  }
  var ENTITIES = {
    amp: "&",
    lt: "<",
    gt: ">",
    quot: '"',
    apos: "'",
    nbsp: " "
  };
  function decodeEntities(text7) {
    return text7.replace(
      /&(#x[0-9a-fA-F]+|#\d+|[a-zA-Z][a-zA-Z0-9]*);/g,
      (match, body) => {
        if (body.startsWith("#x"))
          return String.fromCodePoint(parseInt(body.slice(2), 16));
        if (body.startsWith("#"))
          return String.fromCodePoint(parseInt(body.slice(1), 10));
        return ENTITIES[body] ?? match;
      }
    );
  }
  function textOf2(node) {
    if (node.kind === "text") return decodeEntities(node.value);
    if (node.kind === "raw") return "";
    return node.children.map(textOf2).join("");
  }
  function childElements(element) {
    return element.children.filter(
      (child) => child.kind === "element"
    );
  }
  function walk(element, visit, ancestors = []) {
    for (const child of element.children) {
      if (child.kind !== "element") continue;
      if (visit(child, [...ancestors, element]) === false) continue;
      walk(child, visit, [...ancestors, element]);
    }
  }

  // crates/nerve-extensions/js/extensions/atlassian/confluence/page-lint-refs.ts
  function lintAttachmentRefs(root, attached, warnings) {
    if (!attached) return;
    const missing = /* @__PURE__ */ new Set();
    walk(root, (element) => {
      if (element.name !== "ri:attachment") return void 0;
      const filename = getAttr(element, "ri:filename");
      const ofOtherPage = element.children.some(
        (c) => c.kind === "element" && c.name === "ri:page"
      );
      if (filename && !ofOtherPage && !attached.has(filename))
        missing.add(filename);
      return void 0;
    });
    for (const name of missing) {
      warnings.push(
        `Body references attachment "${name}" that is not on the page; pass it in attachments (or upload it first).`
      );
    }
  }
  function lintTaskIds(root, fixes) {
    const idElements = [];
    walk(root, (element) => {
      if (element.name === "ac:task-id") idElements.push(element);
      return void 0;
    });
    const used = /* @__PURE__ */ new Set();
    let max = 0;
    for (const element of idElements) {
      const id = textOf2(element).trim();
      if (/^\d+$/.test(id)) max = Math.max(max, Number(id));
    }
    let renumbered = 0;
    for (const element of idElements) {
      const id = textOf2(element).trim();
      if (used.has(id)) {
        max += 1;
        element.children = [{ kind: "text", value: String(max) }];
        used.add(String(max));
        renumbered += 1;
      } else used.add(id);
    }
    if (renumbered > 0) {
      fixes.push(
        `Renumbered ${renumbered} duplicate task id${renumbered === 1 ? "" : "s"}.`
      );
    }
  }

  // crates/nerve-extensions/js/extensions/atlassian/confluence/page-lint.ts
  var CONTENT_WIDTH = {
    default: 760,
    wide: 960,
    "full-width": 1800
  };
  var LAYOUT_SHARES = {
    two_equal: [0.5, 0.5],
    two_left_sidebar: [0.3, 0.7],
    two_right_sidebar: [0.7, 0.3],
    three_equal: [1 / 3, 1 / 3, 1 / 3],
    three_with_sidebars: [0.2, 0.6, 0.2]
  };
  var TOC_MIN_SECTIONS = 6;
  var TOC_MIN_WORDS = 600;
  var MIN_COLUMN_PX = 56;
  var CHAR_PX = { upper: 12, other: 8.5, punctuation: 6 };
  var CELL_PADDING_PX = 20;
  var LOZENGE_CHAR_PX = 7;
  var LOZENGE_CHROME_PX = 16;
  var PANEL_MACROS = /* @__PURE__ */ new Set(["info", "note", "warning", "tip", "panel"]);
  function lintStoragePage(storage, options) {
    const root = parseStorage(storage);
    const fixes = [];
    const warnings = [];
    lintLooseInline(root, fixes);
    lintHeadings(root, options.title, fixes, warnings);
    lintToc(root, options.toc !== false, fixes);
    lintTables(root, fixes, warnings);
    lintBlockMacros(root, fixes);
    lintImages(
      root,
      sizeLookup(options.images),
      options.attachments,
      fixes,
      warnings
    );
    lintAttachmentRefs(root, options.attachments, warnings);
    lintTaskIds(root, fixes);
    lintRedundancy(root, warnings);
    return { storage: serializeNode(root), fixes, warnings };
  }
  function sizeLookup(images) {
    if (!images) return () => void 0;
    if (images instanceof Map) return (filename) => images.get(filename);
    return (filename) => images[filename];
  }
  function normalize(text7) {
    return text7.replace(/\s+/g, " ").trim().toLowerCase();
  }
  function headingLevel(node) {
    if (node.kind !== "element") return void 0;
    const match = /^h([1-6])$/.exec(node.name);
    return match ? Number(match[1]) : void 0;
  }
  function macroName(element) {
    return element.name === "ac:structured-macro" ? getAttr(element, "ac:name") : void 0;
  }
  function macroParam(element, name) {
    for (const child of childElements(element)) {
      if (child.name === "ac:parameter" && getAttr(child, "ac:name") === name) {
        return textOf2(child).trim();
      }
    }
    return void 0;
  }
  function isBlank(node) {
    return node.kind === "text" && node.value.trim() === "";
  }
  function significantChildren(element) {
    return element.children.filter((child) => !isBlank(child));
  }
  function pageHeadings(root) {
    const headings = [];
    walk(root, (element) => {
      if (element.name === "ac:structured-macro") return false;
      if (headingLevel(element) !== void 0) headings.push(element);
      return void 0;
    });
    return headings;
  }
  function renameHeading(element, level) {
    element.name = `h${level}`;
  }
  function promoteToH1(root, fixes) {
    const headings = pageHeadings(root);
    if (headings.length === 0) return;
    const top = Math.min(...headings.map((h) => headingLevel(h)));
    if (top <= 1) return;
    const shift = top - 1;
    for (const heading of headings)
      renameHeading(heading, headingLevel(heading) - shift);
    fixes.push(
      `Promoted all headings by ${shift} level${shift === 1 ? "" : "s"} so sections start at H1 (the page title is a separate field).`
    );
  }
  function lintHeadings(root, title, fixes, warnings) {
    promoteToH1(root, fixes);
    const first = significantChildren(root)[0];
    if (first && first.kind === "element" && headingLevel(first) === 1 && normalize(textOf2(first)) === normalize(title)) {
      root.children.splice(root.children.indexOf(first), 1);
      fixes.push(
        `Removed the leading H1 "${textOf2(first).trim()}" that repeats the page title.`
      );
      promoteToH1(root, fixes);
    }
    let previous = 0;
    for (const heading of pageHeadings(root)) {
      const level = headingLevel(heading);
      if (previous > 0 && level > previous + 1) {
        warnings.push(
          `Heading "${textOf2(heading).trim()}" jumps from H${previous} to H${level}; do not skip levels.`
        );
      }
      previous = level;
    }
  }
  function hasMacro(root, name) {
    let found = false;
    walk(root, (element) => {
      if (macroName(element) === name) found = true;
      return void 0;
    });
    return found;
  }
  function wordCount(root) {
    return textOf2(root).split(/\s+/).filter(Boolean).length;
  }
  function lintToc(root, enabled, fixes) {
    if (!enabled || hasMacro(root, "toc")) return;
    const sections = pageHeadings(root).filter(
      (h) => headingLevel(h) === 1
    ).length;
    const words = wordCount(root);
    if (sections < TOC_MIN_SECTIONS && words < TOC_MIN_WORDS) return;
    const toc = {
      kind: "element",
      name: "ac:structured-macro",
      attrs: ' ac:name="toc" ac:schema-version="1"',
      selfClosing: false,
      line: 0,
      children: [
        {
          kind: "element",
          name: "ac:parameter",
          attrs: ' ac:name="maxLevel"',
          selfClosing: false,
          line: 0,
          children: [{ kind: "text", value: "2" }]
        }
      ]
    };
    const first = significantChildren(root)[0];
    const leadingPanel = first && first.kind === "element" && PANEL_MACROS.has(macroName(first) ?? "") ? first : void 0;
    const index = leadingPanel ? root.children.indexOf(leadingPanel) + 1 : 0;
    root.children.splice(index, 0, toc);
    fixes.push(
      `Inserted a table of contents (${sections} sections, ~${words} words)${leadingPanel ? " after the leading panel" : " at the top"}; pass toc: false to opt out.`
    );
  }
  function availableWidth(ancestors, base) {
    let width = base;
    for (let i = ancestors.length - 1; i >= 0; i--) {
      const cell = ancestors[i];
      if (cell.name !== "ac:layout-cell") continue;
      const section = ancestors[i - 1];
      if (section?.name !== "ac:layout-section") break;
      const shares = LAYOUT_SHARES[getAttr(section, "ac:type") ?? ""];
      const index = childElements(section).filter((c) => c.name === "ac:layout-cell").indexOf(cell);
      const share = shares?.[index];
      if (share) width = Math.round(base * share);
      break;
    }
    return width;
  }
  function tableRows(table3) {
    const rows = [];
    for (const child of childElements(table3)) {
      if (child.name === "tr") rows.push(child);
      else if (child.name === "tbody" || child.name === "thead") {
        rows.push(...childElements(child).filter((c) => c.name === "tr"));
      }
    }
    return rows;
  }
  var SHORT_MACROS = /* @__PURE__ */ new Set(["status", "jira"]);
  function cellLength(node) {
    if (node.kind === "text")
      return decodeEntities(node.value).replace(/\s+/g, " ").length;
    if (node.kind === "raw") return 0;
    if (node.name === "ac:structured-macro" && SHORT_MACROS.has(macroName(node) ?? ""))
      return 10;
    if (node.name === "time") return 10;
    if (node.name === "ri:user" || node.name === "ac:link") return 14;
    if (node.name === "ac:parameter" || node.name === "ac:structured-macro")
      return 0;
    return node.children.reduce((sum, child) => sum + cellLength(child), 0);
  }
  function textTokenPx(token) {
    let px = 0;
    for (const ch of token) {
      px += /[A-Z]/.test(ch) ? CHAR_PX.upper : /[\w]/.test(ch) || ch.charCodeAt(0) > 127 ? CHAR_PX.other : CHAR_PX.punctuation;
    }
    return px;
  }
  function longestUnbreakable(node) {
    let best = { px: 0, token: "" };
    const consider = (px, token) => {
      if (px > best.px) best = { px, token };
    };
    const visit = (current) => {
      if (current.kind === "text") {
        for (const token of decodeEntities(current.value).split(/\s+/)) {
          if (token) consider(textTokenPx(token), token);
        }
        return;
      }
      if (current.kind === "raw") return;
      const macro = macroName(current);
      if (macro === "status") {
        const title = macroParam(current, "title") ?? "";
        consider(
          title.length * LOZENGE_CHAR_PX + LOZENGE_CHROME_PX,
          title.toUpperCase()
        );
        return;
      }
      if (macro === "jira") {
        const key = macroParam(current, "key");
        if (key) consider(textTokenPx(key) + 24, key);
        return;
      }
      if (current.name === "time") {
        consider(90, getAttr(current, "datetime") ?? "date");
        return;
      }
      if (current.name === "ri:user" || current.name === "ac:link") {
        consider(110, "@mention");
        return;
      }
      if (current.name === "ac:parameter" || current.name === "ac:structured-macro")
        return;
      current.children.forEach(visit);
    };
    visit(node);
    return best;
  }
  function columnMinimums(rows) {
    const minimums = [];
    for (const row of rows) {
      let position = 0;
      for (const cell of childElements(row)) {
        if (cell.name !== "th" && cell.name !== "td") continue;
        const span = Number(getAttr(cell, "colspan") ?? 1) || 1;
        if (span === 1) {
          const found = longestUnbreakable(cell);
          const need = {
            px: Math.ceil(found.px + CELL_PADDING_PX),
            token: found.token
          };
          if (!minimums[position] || need.px > minimums[position].px)
            minimums[position] = need;
        }
        position += span;
      }
    }
    return minimums;
  }
  function columnWidths(rows, total, minimums) {
    const lengths = [];
    let columns = 0;
    rows.forEach((row) => {
      let position = 0;
      for (const cell of childElements(row)) {
        if (cell.name !== "th" && cell.name !== "td") continue;
        const span = Number(getAttr(cell, "colspan") ?? 1) || 1;
        if (span === 1) (lengths[position] ?? (lengths[position] = [])).push(cellLength(cell));
        position += span;
      }
      columns = Math.max(columns, position);
    });
    if (columns === 0) return void 0;
    const scores = Array.from({ length: columns }, (_, column) => {
      const values = lengths[column] ?? [4];
      const header = values[0];
      const body = values.slice(1);
      const average = body.length ? body.reduce((a, b) => a + b, 0) / body.length : header;
      const longest = body.length ? Math.max(...body) : header;
      const score = Math.max(
        header,
        0.6 * average + 0.4 * Math.min(longest, 3 * Math.max(average, 1))
      );
      return Math.min(80, Math.max(6, score));
    });
    const floors = scores.map(
      (_, column) => Math.max(MIN_COLUMN_PX, minimums[column]?.px ?? 0)
    );
    const widths = scores.map(() => 0);
    const pinned = /* @__PURE__ */ new Set();
    for (let round = 0; round <= scores.length; round++) {
      const free = scores.map((_, i) => i).filter((i) => !pinned.has(i));
      const remaining = total - [...pinned].reduce((sum, i) => sum + floors[i], 0);
      const weight = free.reduce((sum, i) => sum + scores[i], 0);
      let changed = false;
      for (const i of free) {
        widths[i] = Math.max(0, remaining) * scores[i] / weight;
        if (widths[i] < floors[i]) {
          pinned.add(i);
          changed = true;
        }
      }
      if (!changed) break;
    }
    for (const i of pinned) widths[i] = floors[i];
    const rounded = widths.map((w) => Math.round(w));
    const drift = total - rounded.reduce((a, b) => a + b, 0);
    const widest = rounded.indexOf(Math.max(...rounded));
    rounded[widest] = rounded[widest] + drift;
    return rounded;
  }
  function warnExplicitWidths(table3, colgroup, warnings) {
    const rows = tableRows(table3);
    const minimums = columnMinimums(rows);
    const headers = childElements(rows[0] ?? table3).filter(
      (c) => c.name === "th" || c.name === "td"
    );
    childElements(colgroup).filter((col) => col.name === "col").forEach((col, index) => {
      const width = Number(
        /width\s*:\s*([\d.]+)/.exec(getAttr(col, "style") ?? "")?.[1] ?? getAttr(col, "width")
      );
      const need = minimums[index];
      if (!Number.isFinite(width) || !need || need.px <= width) return;
      const title = headers[index] ? textOf2(headers[index]).trim() : "";
      warnings.push(
        `Column ${title ? `"${title}"` : index + 1} is ${Math.round(width)}px; "${need.token}" needs about ${Math.ceil(need.px / 5) * 5}px and will wrap.`
      );
    });
  }
  function colHasWidth(col) {
    return /width\s*:/.test(getAttr(col, "style") ?? "") || getAttr(col, "width") !== void 0;
  }
  function lintTables(root, fixes, warnings) {
    walk(root, (element, ancestors) => {
      if (element.name !== "table") return void 0;
      const existing = childElements(element).find(
        (child) => child.name === "colgroup"
      );
      if (existing && childElements(existing).some(colHasWidth)) {
        warnExplicitWidths(element, existing, warnings);
        return void 0;
      }
      const layout = getAttr(element, "data-layout") ?? "default";
      const base = CONTENT_WIDTH[layout] ?? CONTENT_WIDTH.default;
      const total = availableWidth(ancestors, base);
      const rows = tableRows(element);
      const widths = columnWidths(rows, total, columnMinimums(rows));
      if (!widths) return void 0;
      const colgroup = {
        kind: "element",
        name: "colgroup",
        attrs: "",
        selfClosing: false,
        line: 0,
        children: widths.map((width) => ({
          kind: "element",
          name: "col",
          attrs: ` style="width: ${width}px;"`,
          selfClosing: true,
          children: [],
          line: 0
        }))
      };
      if (existing)
        element.children[element.children.indexOf(existing)] = colgroup;
      else element.children.unshift(colgroup);
      if (getAttr(element, "data-layout") === void 0)
        setAttr(element, "data-layout", "default");
      fixes.push(
        `Set column widths on a ${widths.length}-column table (${widths.join(", ")} px).`
      );
      return void 0;
    });
  }
  var MIN_READABLE_SCALE = 0.8;
  function warnIfDownscaled(warnings, label, original, shown) {
    if (!original || shown >= original * MIN_READABLE_SCALE) return;
    warnings.push(
      `Image "${label}" is scaled from ${original}px to ${shown}px (${Math.round(shown / original * 100)}%); its text may be hard to read. Use a narrower image (for diagrams e.g. flowchart TB or fewer nodes per row) whose natural width is close to ${shown}px.`
    );
  }
  function lintImages(root, sizeOf, attached, fixes, warnings) {
    walk(root, (element, ancestors) => {
      if (element.name !== "ac:image") return void 0;
      const attachment = childElements(element).find(
        (child) => child.name === "ri:attachment"
      );
      const url = childElements(element).find((child) => child.name === "ri:url");
      const filename = attachment ? getAttr(attachment, "ri:filename") : void 0;
      const label = filename ?? (url ? getAttr(url, "ri:value") : void 0) ?? "image";
      if (filename && /\.(svg|webp)$/i.test(filename)) {
        warnings.push(
          `Image "${filename}" is ${filename.split(".").pop().toUpperCase()}; use PNG or JPEG so Confluence renders it reliably.`
        );
      }
      const available = availableWidth(ancestors, CONTENT_WIDTH.default);
      const given = Number(getAttr(element, "ac:width"));
      if (Number.isFinite(given) && given > 0) {
        if (given > available) {
          setAttr(element, "ac:width", String(available));
          removeAttr(element, "ac:height");
          fixes.push(
            `Clamped image "${label}" from ${given}px to the content width ${available}px.`
          );
          const original = filename ? sizeOf(filename)?.width : void 0;
          warnIfDownscaled(warnings, label, original, available);
        }
        return void 0;
      }
      const size = filename ? sizeOf(filename) : void 0;
      if (size) {
        const width = Math.min(size.width, available);
        setAttr(element, "ac:width", String(width));
        fixes.push(
          `Set image "${label}" width to ${width}px (original ${size.width}px, content ${available}px).`
        );
        warnIfDownscaled(warnings, label, size.width, width);
      } else if (!(filename && attached && !attached.has(filename))) {
        warnings.push(
          `Image "${label}" has no width and its original size is unknown; set ac:width (max ${available}px).`
        );
      }
      return void 0;
    });
  }
  function lintRedundancy(root, warnings) {
    const containers = [root];
    walk(root, (element) => {
      containers.push(element);
      return void 0;
    });
    for (const container of containers) {
      const children2 = significantChildren(container);
      children2.forEach((node, index) => {
        const level = headingLevel(node);
        if (level === void 0 || node.kind !== "element") return;
        const text7 = textOf2(node).trim();
        const next = children2[index + 1];
        if (next?.kind === "element" && PANEL_MACROS.has(macroName(next) ?? "") && normalize(macroParam(next, "title") ?? "") === normalize(text7) && text7) {
          warnings.push(
            `Heading "${text7}" is immediately followed by a panel with the same title; drop one.`
          );
        }
        const rest = [];
        for (const sibling of children2.slice(index + 1)) {
          if (headingLevel(sibling) !== void 0) break;
          rest.push(sibling);
        }
        const nextHeading = children2.slice(index + 1).find((s) => headingLevel(s) !== void 0);
        if (rest.length === 0 && (!nextHeading || headingLevel(nextHeading) <= level)) {
          warnings.push(`Section "${text7}" is empty.`);
        }
        let only = rest.length === 1 ? rest[0] : void 0;
        if (only?.kind === "element" && only.name === "p") {
          const inner = significantChildren(only);
          only = inner.length === 1 ? inner[0] : void 0;
        }
        if (only?.kind === "element" && macroName(only) === "jira") {
          const key = macroParam(only, "key");
          if (key && normalize(key) === normalize(text7)) {
            warnings.push(
              `Heading "${text7}" only repeats the key of the single Jira macro below it; drop the heading or add context.`
            );
          }
        }
      });
    }
  }
  var BLOCK_CONTAINERS = /* @__PURE__ */ new Set([
    "#root",
    "ac:rich-text-body",
    "ac:layout-cell",
    "blockquote"
  ]);
  var INLINE_ELEMENTS = /* @__PURE__ */ new Set([
    "a",
    "strong",
    "em",
    "b",
    "i",
    "u",
    "s",
    "del",
    "sub",
    "sup",
    "code",
    "span",
    "br",
    "time",
    "ac:link",
    "ac:emoticon",
    "ac:inline-comment-marker"
  ]);
  var INLINE_MACROS = /* @__PURE__ */ new Set(["status"]);
  function isInlineNode(node) {
    if (node.kind === "text") return node.value.trim() !== "";
    if (node.kind === "raw") return false;
    if (INLINE_ELEMENTS.has(node.name)) return true;
    const name = macroName(node);
    return name !== void 0 && (INLINE_MACROS.has(name) || name === "jira" && macroParam(node, "key") !== void 0);
  }
  function paragraph(children2) {
    return {
      kind: "element",
      name: "p",
      attrs: "",
      selfClosing: false,
      children: children2,
      line: 0
    };
  }
  function lintLooseInline(root, fixes) {
    let wrapped = 0;
    const visit = (container) => {
      if (BLOCK_CONTAINERS.has(container.name)) {
        const result = [];
        let run = [];
        const flush = () => {
          const trailing = [];
          while (run.length > 0 && !isInlineNode(run.at(-1)))
            trailing.unshift(run.pop());
          if (run.length > 0) {
            result.push(paragraph(run));
            wrapped++;
          }
          result.push(...trailing);
          run = [];
        };
        for (const child of container.children) {
          if (isInlineNode(child)) run.push(child);
          else if (run.length > 0 && child.kind === "text" && child.value.trim() === "")
            run.push(child);
          else {
            flush();
            result.push(child);
          }
        }
        flush();
        container.children = result;
      }
      for (const child of container.children)
        if (child.kind === "element") visit(child);
    };
    visit(root);
    if (wrapped > 0) {
      fixes.push(
        `Wrapped ${wrapped} run${wrapped === 1 ? "" : "s"} of loose inline content (text, dates, links, lozenges) in <p>; keep inline items inside storage.p(...) so they stay on one line.`
      );
    }
  }
  function lintBlockMacros(root, fixes) {
    let count = 0;
    walk(root, (element) => {
      if (macroName(element) !== "jira" || getAttr(element, "data-layout") !== void 0)
        return void 0;
      const isList = ["jqlQuery", "jql", "url"].some(
        (name) => macroParam(element, name) !== void 0
      );
      if (!isList) return void 0;
      setAttr(element, "data-layout", "default");
      count++;
      return void 0;
    });
    if (count > 0) {
      fixes.push(
        `Set data-layout="default" on ${count} Jira issue list macro${count === 1 ? "" : "s"} so they stay within the content width.`
      );
    }
  }

  // crates/nerve-extensions/js/extensions/atlassian/confluence/page-resolution.ts
  async function fetchPageCurrent(connection, pageId) {
    return confluenceRequest(connection, {
      parse: jsonObject,
      path: `/pages/${pathSegment(pageId)}`,
      query: { "body-format": "storage" }
    });
  }

  // crates/nerve-extensions/js/extensions/atlassian/confluence/lossy.ts
  var KINDS = [
    [(m) => m[1], /<ac:structured-macro\b[^>]*?\bac:name="([^"]*)"/g],
    [() => "layout", /<ac:layout\b/g],
    [() => "image", /<ac:image\b/g],
    [() => "task-list", /<ac:task-list\b/g],
    [() => "link", /<ac:link\b/g],
    [() => "mention", /<ri:user\b/g],
    [(m) => `adf ${m[1]}`, /<ac:adf-node\b[^>]*?\btype="([^"]*)"/g]
  ];
  function counts(storage) {
    const found = /* @__PURE__ */ new Map();
    for (const [label, re] of KINDS) {
      for (const match of storage.matchAll(re)) {
        const key = label(match);
        found.set(key, (found.get(key) ?? 0) + 1);
      }
    }
    return found;
  }
  function removedElements(before, after) {
    const next = counts(after);
    return [...counts(before)].map(([key, n]) => [key, n - (next.get(key) ?? 0)]).filter(([, dropped]) => dropped > 0).map(([key, dropped]) => `${dropped} ${key}`).join(", ");
  }

  // crates/nerve-extensions/js/extensions/atlassian/confluence/partial-write.ts
  var import_extension_api11 = __toESM(require_extension_api(), 1);
  function partialWriteFailure(error, done) {
    const reason = error instanceof Error ? error.message : String(error);
    const message = `${reason} (${done})`;
    return error instanceof import_extension_api11.ExtensionError ? new import_extension_api11.ExtensionError(error.code, message) : new Error(message, { cause: error });
  }

  // crates/nerve-extensions/js/extensions/atlassian/shared/image-size.ts
  var u16be = (b, at) => b[at] << 8 | b[at + 1];
  var u32be = (b, at) => (b[at] << 24 | b[at + 1] << 16 | b[at + 2] << 8 | b[at + 3]) >>> 0;
  function imageSize(bytes) {
    if (bytes.length >= 24 && bytes[0] === 137 && bytes[1] === 80) {
      const width = u32be(bytes, 16);
      const height = u32be(bytes, 20);
      return width > 0 && height > 0 ? { width, height } : void 0;
    }
    if (bytes.length >= 10 && bytes[0] === 71 && bytes[1] === 73) {
      const width = bytes[6] | bytes[7] << 8;
      const height = bytes[8] | bytes[9] << 8;
      return width > 0 && height > 0 ? { width, height } : void 0;
    }
    if (bytes.length > 4 && bytes[0] === 255 && bytes[1] === 216) {
      let at = 2;
      while (at + 9 < bytes.length) {
        if (bytes[at] !== 255) return void 0;
        const marker = bytes[at + 1];
        if (marker === 255) {
          at += 1;
          continue;
        }
        const isFrame = marker >= 192 && marker <= 207 && marker !== 196 && marker !== 200 && marker !== 204;
        if (isFrame) {
          const height = u16be(bytes, at + 5);
          const width = u16be(bytes, at + 7);
          return width > 0 && height > 0 ? { width, height } : void 0;
        }
        at += 2 + u16be(bytes, at + 2);
      }
    }
    return void 0;
  }

  // crates/nerve-extensions/js/extensions/atlassian/confluence/page-writes.ts
  function reportPage(ctx, page) {
    ctx.report[page.action](`page ${page.id} "${page.title}"`);
    const parts = [
      `Page ${page.id} "${page.title}" ${page.action}${page.version ? ` (v${page.version})` : ""}`
    ];
    if (page.fixes.length > 0) parts.push(`fixes: ${page.fixes.join("; ")}`);
    if (page.warnings.length > 0)
      parts.push(`warnings: ${page.warnings.join("; ")}`);
    if (page.fixes.length + page.warnings.length === 0) parts.push("lint clean");
    ctx.report.note(parts.join(" · "));
  }
  async function uploadAttachment2(session, pageId, file, comment) {
    const uploaded = await uploadAttachment(session, pageId, file, comment);
    const label = `attachment ${uploaded.id} on page ${pageId}`;
    if ((uploaded.version ?? 1) > 1)
      session.ctx.report.updated(`${label} (new version)`);
    else session.ctx.report.created(label);
    return uploaded;
  }
  function attachmentSpecs(value) {
    if (value === void 0) return [];
    if (!Array.isArray(value)) {
      throw new Error(
        "attachments must be an array of file handles or { file, filename? }."
      );
    }
    return value.map(parseAttachmentSpec);
  }
  function finalizeBody(body, title, toc, attachments, context = {}) {
    const images = /* @__PURE__ */ new Map();
    for (const [name, size] of context.existing ?? []) {
      if (size) images.set(name, size);
    }
    for (const file of attachments) {
      if (file.width && file.height) {
        images.set(file.filename, { width: file.width, height: file.height });
      }
    }
    const known = /* @__PURE__ */ new Set([
      ...context.existing?.keys() ?? [],
      ...attachments.map((file) => file.filename)
    ]);
    try {
      return lintStoragePage(body, { title, toc, images, attachments: known });
    } catch (error) {
      if (error instanceof StorageXmlError) {
        throw new Error(
          `Page body is not well-formed storage XHTML: ${error.message}`,
          { cause: error }
        );
      }
      throw error;
    }
  }
  async function listPageAttachments(session, connection, pageId) {
    const response = await confluenceRequest(connection, {
      parse: jsonObject,
      path: `/pages/${pathSegment2(pageId)}/attachments`,
      query: { limit: 250 }
    });
    return valuesFromConfluenceList(response).flatMap((raw) => {
      const item = raw;
      return typeof item.title === "string" ? [
        {
          title: item.title,
          downloadLink: typeof item.downloadLink === "string" ? item.downloadLink : void 0,
          mediaType: typeof item.mediaType === "string" ? item.mediaType : ""
        }
      ] : [];
    });
  }
  var attachmentRefs = (storage) => new Set(
    [...storage.matchAll(/<ri:attachment\b[^>]*\bri:filename="([^"]*)"/g)].map(
      (m) => m[1]
    )
  );
  function unsizedImageFiles(storage) {
    const names = /* @__PURE__ */ new Set();
    for (const [, attrs, inner] of storage.matchAll(
      /<ac:image\b([^>]*)>([\s\S]*?)<\/ac:image>/g
    )) {
      if (/\bac:width=/.test(attrs)) continue;
      const name = /<ri:attachment\b[^>]*\bri:filename="([^"]*)"/.exec(
        inner
      )?.[1];
      if (name) names.add(name);
    }
    return names;
  }
  var MAX_SIZED_DOWNLOADS = 8;
  async function existingReferenced(session, connection, pageId, storage, uploaded) {
    const wanted = [...attachmentRefs(storage)].filter(
      (name) => !uploaded.includes(name)
    );
    const found = /* @__PURE__ */ new Map();
    if (wanted.length === 0) return found;
    const onPage = await listPageAttachments(session, connection, pageId);
    const unsized = unsizedImageFiles(storage);
    let downloads = 0;
    for (const name of wanted) {
      const item = onPage.find((candidate) => candidate.title === name);
      if (!item) continue;
      let size;
      if (unsized.has(name) && item.downloadLink && /^image\/(png|jpeg)$/.test(item.mediaType) && downloads < MAX_SIZED_DOWNLOADS) {
        downloads += 1;
        const bytes = await confluenceDownload(
          connection,
          item.downloadLink
        ).catch(() => void 0);
        if (bytes && bytes.byteLength <= MAX_STREAMED_FILE_BYTES) {
          size = imageSize(bytes);
        }
      }
      found.set(name, size);
    }
    return found;
  }
  function bodySource(options) {
    const body = pageBodyOption(options);
    const bodyFile = options.bodyFile === void 0 ? void 0 : nonEmptyString2(options.bodyFile, "bodyFile");
    if (body !== void 0 && bodyFile !== void 0) {
      throw new Error("Pass body or bodyFile, not both.");
    }
    return { body, bodyFile };
  }
  function pageUrl(connection, page) {
    return pageWebUrl(connection.siteUrl, page) ?? `${connection.siteUrl}/wiki/pages/viewpage.action?pageId=${String(page.id ?? "")}`;
  }
  function compactPage(connection, page, fallback2 = {}) {
    const version = page.version;
    return {
      id: String(page.id ?? ""),
      title: typeof page.title === "string" ? page.title : fallback2.title ?? null,
      url: pageUrl(connection, page),
      version: typeof version?.number === "number" ? version.number : fallback2.version ?? null
    };
  }
  function versionOption(value) {
    if (value === void 0) return void 0;
    if (typeof value !== "number" || !Number.isInteger(value) || value < 1) {
      throw new Error("version must be the page version number you read.");
    }
    return value;
  }
  function pageBodyOption(options) {
    if (options.body !== void 0 && typeof options.body !== "string") {
      throw new Error(
        "body must be RichText: a Markdown string, storage.* output or an array of those."
      );
    }
    return options.body;
  }
  var confluencePageWriteMethods = [
    defineMethod({
      product: "confluence",
      path: "pages.create",
      risk: "external_write",
      options: ["space", "title", "parent", "body", "toc", "attachments"],
      signature: "/** Linted on write. Pass `attachments` for files the body references. */ create(options: { space?: string; title: string; parent?: string; body: RichText; toc?: boolean; attachments?: AttachmentInput[] }): Promise<PageWrite>",
      parse: (options) => {
        const body = pageBodyOption(options) ?? "";
        if (!body.trim()) throw new Error("body must not be empty.");
        return {
          space: optionalText(options.space),
          title: nonEmptyString2(options.title, "title"),
          parent: options.parent === void 0 ? void 0 : nonEmptyString2(options.parent, "parent"),
          body,
          toc: options.toc !== false,
          attachments: attachmentSpecs(options.attachments)
        };
      },
      authorize: ({ space, title }) => ({
        targets: space ? [confluenceSpace(space)] : [],
        summary: `${space ?? "default space"}/${title}`
      }),
      // Attaching files is part of creating the page; only the file reads need their own check.
      authorizeAlso: ({ attachments }) => attachmentReadAuthorizations(attachments),
      resource: ({ space }) => `space ${space ?? "(default)"}`,
      async run({ space, title, parent, body, toc, attachments }, session) {
        const connection = session.connection;
        const loaded = await loadAttachments(attachments, session);
        const page = finalizeBody(body, title, toc, loaded);
        const { spaceId } = await resolveSpace(session, space);
        const created = await confluenceRequest(connection, {
          parse: jsonObject,
          method: "POST",
          path: "/pages",
          body: {
            spaceId,
            title,
            ...parent ? { parentId: parent } : {},
            status: "current",
            body: { representation: "storage", value: page.storage }
          }
        });
        const result = compactPage(connection, created, { title, version: 1 });
        const uploaded = [];
        let version = result.version;
        try {
          for (const [index, file] of loaded.entries()) {
            uploaded.push(
              await uploadAttachment2(
                session,
                result.id,
                file,
                attachments[index].comment
              )
            );
          }
          if (uploaded.length > 0 && page.storage.includes("ri:attachment")) {
            const updated = await confluenceRequest(connection, {
              parse: jsonObject,
              method: "PUT",
              path: `/pages/${pathSegment2(result.id)}`,
              body: {
                id: result.id,
                status: "current",
                title,
                ...parent ? { parentId: parent } : {},
                body: { representation: "storage", value: page.storage },
                version: {
                  number: (version ?? 1) + 1,
                  message: "Attach images"
                }
              }
            });
            version = updated.version?.number ?? (version ?? 1) + 1;
          }
        } catch (error) {
          const stored = uploaded.map((file) => file.filename);
          throw partialWriteFailure(
            error,
            `page ${result.id} (${result.url}) was already created with its body; ${stored.length > 0 ? `uploaded: ${stored.join(", ")}; the remaining attachments` : "its attachments"} and image references are missing. Fix that page with confluence.pages.update / attachments.upload; do not create it again`
          );
        }
        const warnings = page.warnings;
        reportPage(session.ctx, {
          action: "created",
          id: result.id,
          title: result.title ?? title,
          version,
          fixes: page.fixes,
          warnings
        });
        return {
          ...result,
          version,
          fixes: page.fixes,
          warnings,
          ...uploaded.length ? { attachments: uploaded } : {}
        };
      }
    }),
    defineMethod({
      product: "confluence",
      path: "pages.update",
      risk: "external_write",
      options: [
        "id",
        "version",
        "title",
        "body",
        "bodyFile",
        "allowRemoving",
        "message",
        "toc",
        "attachments"
      ],
      signature: '/** Replaces the whole body. Edit: [page.body, "## New"], storage.replaceSection(page.body, heading, content), or pages.download + bodyFile (exclusive with body). Dropping macros/layouts/images/mentions throws unless allowRemoving. Pass the version you read (CONFLICT if newer). */ update(options: { id: string; version?: number; title?: string; body?: RichText; bodyFile?: FileHandle; allowRemoving?: boolean; message?: string; toc?: boolean; attachments?: AttachmentInput[] }): Promise<PageWrite>',
      parse: (options) => {
        const { body, bodyFile } = bodySource(options);
        const title = optionalText(options.title);
        if (body === void 0 && bodyFile === void 0 && !title) {
          throw new Error("Provide a title, a body or a bodyFile to update.");
        }
        return {
          id: nonEmptyString2(options.id, "id"),
          version: versionOption(options.version),
          title,
          body,
          bodyFile,
          allowRemoving: options.allowRemoving === true,
          message: optionalText(options.message),
          toc: options.toc !== false,
          attachments: attachmentSpecs(options.attachments)
        };
      },
      authorize: ({ id }) => ({
        targets: [confluencePage(id)],
        summary: id
      }),
      authorizeAlso: ({ bodyFile, attachments }) => attachmentReadAuthorizations([
        ...attachments,
        ...bodyFile ? [{ file: bodyFile }] : []
      ]),
      resource: ({ id }) => `page ${id}`,
      async run({
        id,
        version,
        title,
        body: inlineBody,
        bodyFile,
        allowRemoving,
        message,
        toc,
        attachments
      }, session) {
        const connection = session.connection;
        const loaded = await loadAttachments(attachments, session);
        const body = bodyFile === void 0 ? inlineBody : new TextDecoder().decode(
          (await session.ctx.artifacts.read(bodyFile)).bytes
        );
        const current = await fetchPageCurrent(connection, id);
        const currentVersion = current.version?.number;
        if (typeof currentVersion !== "number") {
          throw new Error(
            `Could not determine current version of Confluence page ${id}.`
          );
        }
        if (version !== void 0 && version !== currentVersion) {
          throw codedError(
            "CONFLICT",
            `page ${id} is at v${currentVersion}, you read v${version}; re-read the page and reapply your change`
          );
        }
        const currentBody = current.body?.storage?.value;
        const nextTitle = title ?? (typeof current.title === "string" ? current.title : id);
        const page = body !== void 0 ? finalizeBody(body, nextTitle, toc, loaded, {
          existing: await existingReferenced(
            session,
            connection,
            id,
            body,
            loaded.map((file) => file.filename)
          )
        }) : {
          storage: typeof currentBody === "string" ? currentBody : "",
          fixes: [],
          warnings: []
        };
        if (body !== void 0 && !allowRemoving) {
          const removed = removedElements(
            typeof currentBody === "string" ? currentBody : "",
            page.storage
          );
          if (removed) {
            throw new Error(
              `update would remove ${removed}. Build the body from the current one ([page.body, ...] or storage.replaceSection(page.body, ...) after pages.get({ id, body: "storage" })), or pass allowRemoving: true.`
            );
          }
        }
        const uploaded = [];
        let updated;
        try {
          for (const [index, file] of loaded.entries()) {
            uploaded.push(
              await uploadAttachment2(
                session,
                id,
                file,
                attachments[index].comment
              )
            );
          }
          updated = await confluenceRequest(connection, {
            parse: jsonObject,
            method: "PUT",
            path: `/pages/${pathSegment2(id)}`,
            body: {
              id,
              status: "current",
              title: nextTitle,
              ...current.parentId ? { parentId: current.parentId } : {},
              body: { representation: "storage", value: page.storage },
              version: {
                number: currentVersion + 1,
                ...message ? { message } : {}
              }
            }
          });
        } catch (error) {
          if (uploaded.length === 0) throw error;
          throw partialWriteFailure(
            error,
            `page ${id} was not saved, but these attachments were already uploaded: ${uploaded.map((file) => file.filename).join(", ")}`
          );
        }
        const result = compactPage(
          connection,
          { ...updated, id },
          { title: nextTitle, version: currentVersion + 1 }
        );
        reportPage(session.ctx, {
          action: "updated",
          id,
          title: result.title ?? nextTitle,
          version: result.version,
          fixes: page.fixes,
          warnings: page.warnings
        });
        return {
          ...result,
          fixes: page.fixes,
          warnings: page.warnings,
          ...uploaded.length ? { attachments: uploaded } : {}
        };
      }
    }),
    defineMethod({
      product: "confluence",
      path: "pages.download",
      risk: "external_read",
      bare: "id",
      options: ["id", "attachments"],
      signature: "/** Saves storage XHTML as artifact:page-<id>.xhtml; edit it, then pages.update({ id, version, bodyFile: file }). attachments: true also saves attachments. */ download(options: string | { id: string; attachments?: boolean }): Promise<{ file: FileHandle; version: number; title: string; attachments?: { filename: string; file: FileHandle }[]; skipped?: string[] }>",
      parse: (options) => ({
        id: nonEmptyString2(options.id, "id"),
        attachments: options.attachments === true
      }),
      authorize: ({ id }) => ({
        targets: [confluencePage(id)],
        summary: id
      }),
      resource: ({ id }) => `page ${id}`,
      async run({ id, attachments }, session) {
        const connection = session.connection;
        const page = await fetchPageCurrent(connection, id);
        const storage = page.body?.storage?.value;
        const file = (await session.ctx.artifacts.write(
          `page-${id.replace(/[^A-Za-z0-9_-]/g, "_")}.xhtml`,
          typeof storage === "string" ? storage : "",
          "application/xhtml+xml"
        )).handle;
        const versionNumber = page.version?.number;
        const result = {
          file,
          version: typeof versionNumber === "number" ? versionNumber : null,
          title: typeof page.title === "string" ? page.title : id
        };
        if (attachments) {
          const saved = [];
          const skipped = [];
          for (const item of await listPageAttachments(session, connection, id)) {
            const bytes = item.downloadLink ? await confluenceDownload(connection, item.downloadLink) : void 0;
            if (!bytes || bytes.byteLength > MAX_STREAMED_FILE_BYTES) {
              skipped.push(item.title);
              continue;
            }
            saved.push({
              filename: item.title,
              file: (await session.ctx.artifacts.write(
                `${id}-${artifactNameFor(item.title)}`.slice(0, 128),
                bytes,
                mediaTypeFor(item.title)
              )).handle
            });
          }
          result.attachments = saved;
          if (skipped.length > 0) result.skipped = skipped;
        }
        return result;
      }
    })
  ];

  // crates/nerve-extensions/js/extensions/atlassian/confluence/extra-methods.ts
  var MAX_LIST_PAGES = 5;
  var LABEL_PATTERN = /^[\p{L}\p{N}_-]+$/u;
  var LABEL_RULE = 'labels are lowercase letters, digits, "-" and "_" (no ".", ":", "/" or other punctuation); spaces become "-"';
  function nextCursor(response) {
    const next = response._links?.next;
    return typeof next === "string" ? new URL(next, "https://example.invalid").searchParams.get("cursor") ?? void 0 : void 0;
  }
  function normalizeLabels(value) {
    const labels = (Array.isArray(value) ? value : [value]).map((label) => typeof label === "string" ? label.trim() : "").filter(Boolean).map((label) => label.toLowerCase().replace(/\s+/g, "-"));
    if (labels.length === 0) {
      throw new Error("labels must be a non-empty string or array of strings.");
    }
    for (const label of labels) {
      if (label.length > 255 || !LABEL_PATTERN.test(label)) {
        const bad = [...label].filter((c) => !LABEL_PATTERN.test(c));
        throw new Error(
          `Invalid label "${label}"${bad.length ? ` (remove ${[...new Set(bad)].map((c) => `"${c}"`).join(" ")})` : ""}: ${LABEL_RULE}.`
        );
      }
    }
    return [...new Set(labels)];
  }
  async function authorizeLookedUp(ctx, check) {
    await ctx.authorize(check);
  }
  function storageBodyOption(options) {
    const body = options.body;
    if (typeof body !== "string" || !body.trim()) {
      throw new Error("body must be a non-empty RichText.");
    }
    assertWellFormedStorage(body);
    return body;
  }
  var confluenceExtraMethods = [
    defineMethod({
      product: "confluence",
      path: "attachments.list",
      risk: "external_read",
      bare: "id",
      options: ["id"],
      signature: "/** Of a page (id = page id). */ list(options: string | { id: string }): Promise<AttachmentInfo[]>",
      parse: (options) => ({ id: nonEmptyString2(options.id, "id") }),
      authorize: ({ id }) => ({ targets: [confluencePage(id)], summary: id }),
      resource: ({ id }) => `page ${id}`,
      async run({ id }, session) {
        const connection = session.connection;
        const items = [];
        let cursor;
        for (let round = 0; round < MAX_LIST_PAGES; round++) {
          const response = await confluenceRequest(connection, {
            parse: jsonObject,
            path: `/pages/${pathSegment2(id)}/attachments`,
            query: { limit: 250, cursor }
          });
          items.push(...valuesFromConfluenceList(response));
          cursor = nextCursor(response);
          if (!cursor) break;
        }
        return items.map((item) => ({
          id: String(item.id ?? ""),
          filename: String(item.title ?? ""),
          size: Number(item.fileSize ?? 0),
          mediaType: String(item.mediaType ?? ""),
          version: Number(item.version?.number ?? 1),
          ...typeof item.comment === "string" && item.comment ? { comment: item.comment } : {}
        }));
      }
    }),
    defineMethod({
      product: "confluence",
      path: "attachments.delete",
      risk: "destructive",
      bare: "id",
      options: ["id"],
      signature: "/** id from attachments.list. */ delete(options: string | { id: string }): Promise<{ id: string }>",
      parse: (options) => ({ id: nonEmptyString2(options.id, "id") }),
      // The direct tool wants a page id: look the attachment's page up, then authorize.
      resource: ({ id }) => `attachment ${id}`,
      async run({ id }, session, ctx) {
        const connection = session.connection;
        const attachment = await confluenceRequest(connection, {
          parse: jsonObject,
          path: `/attachments/${pathSegment2(id)}`
        });
        const pageId = attachment.pageId;
        if (pageId === void 0 || pageId === null || pageId === "") {
          throw codedError(
            "NOT_FOUND",
            `Attachment ${id} is not on a page; it cannot be deleted from here.`
          );
        }
        await authorizeLookedUp(ctx, {
          operation: "confluence.attachments.delete",
          targets: [confluenceAttachment(id), confluencePage(String(pageId))],
          risk: "destructive"
        });
        await confluenceRequest(connection, {
          method: "DELETE",
          path: `/attachments/${pathSegment2(id)}`
        });
        session.ctx.report.deleted(`attachment ${id}`);
        return { id };
      }
    }),
    defineMethod({
      product: "confluence",
      path: "labels.add",
      risk: "external_write",
      options: ["id", "labels"],
      signature: '/** Labels are lowercase without spaces: case is folded and spaces become "-"; other punctuation (including ".") throws. */ add(options: { id: string; labels: string | string[] }): Promise<{ id: string; labels: string[] }>',
      parse: (options) => ({
        id: nonEmptyString2(options.id, "id"),
        labels: normalizeLabels(options.labels)
      }),
      authorize: ({ id, labels }) => ({
        targets: [confluencePage(id)],
        summary: `${id} +${labels.join(",")}`
      }),
      resource: ({ id }) => `page ${id}`,
      async run({ id, labels }, session) {
        try {
          await confluenceRequest(session.connection, {
            api: "v1",
            method: "POST",
            path: `/content/${pathSegment2(id)}/label`,
            body: labels.map((name) => ({ prefix: "global", name }))
          });
        } catch (error) {
          if (error instanceof Error && error.message.includes("label.contains.invalid.chars")) {
            throw new Error(
              `Invalid label in ${labels.map((l) => `"${l}"`).join(", ")}: ${LABEL_RULE}.`,
              { cause: error }
            );
          }
          throw error;
        }
        return { id, labels };
      }
    }),
    defineMethod({
      product: "confluence",
      path: "labels.remove",
      risk: "external_write",
      options: ["id", "labels"],
      signature: "remove(options: { id: string; labels: string | string[] }): Promise<{ id: string; labels: string[] }>",
      parse: (options) => ({
        id: nonEmptyString2(options.id, "id"),
        labels: normalizeLabels(options.labels)
      }),
      authorize: ({ id, labels }) => ({
        targets: [confluencePage(id)],
        summary: `${id} -${labels.join(",")}`
      }),
      resource: ({ id }) => `page ${id}`,
      async run({ id, labels }, session) {
        const connection = session.connection;
        const current = await confluenceRequest(connection, {
          api: "v1",
          parse: jsonObject,
          path: `/content/${pathSegment2(id)}/label`
        });
        const have = (Array.isArray(current.results) ? current.results : []).map((item) => String(item.name ?? "")).filter(Boolean);
        const absent = labels.filter((label) => !have.includes(label));
        if (absent.length > 0) {
          throw codedError(
            "NOT_FOUND",
            `Page ${id} has no label ${absent.map((l) => `"${l}"`).join(", ")}; nothing was removed. Current labels: ${have.join(", ") || "(none)"}.`
          );
        }
        const done = [];
        for (const label of labels) {
          try {
            await confluenceRequest(connection, {
              api: "v1",
              method: "DELETE",
              path: `/content/${pathSegment2(id)}/label`,
              query: { name: label }
            });
            done.push(label);
          } catch (error) {
            const missing = hasStatus(error, 404);
            const reason = missing ? codedError("NOT_FOUND", `Page ${id} has no label "${label}".`) : error;
            throw done.length ? partialWriteFailure(reason, `already removed: ${done.join(", ")}`) : reason;
          }
        }
        return { id, labels };
      }
    }),
    defineMethod({
      product: "confluence",
      path: "pages.move",
      risk: "external_write",
      options: ["id", "parent", "before", "after"],
      signature: '/** One target: parent (last child), before or after (sibling id). Another space moves the page and children there. */ move(options: { id: string } & ({ parent: string } | { before: string } | { after: string })): Promise<{ id: string; position: "append" | "before" | "after"; target: string }>',
      parse: (options) => {
        const given = ["parent", "before", "after"].filter(
          (key2) => options[key2] !== void 0
        );
        if (given.length !== 1) {
          throw new Error(
            "Give exactly one of parent (move under it), before or after (a sibling page id)."
          );
        }
        const key = given[0];
        return {
          id: nonEmptyString2(options.id, "id"),
          position: key === "parent" ? "append" : key,
          target: nonEmptyString2(options[key], key)
        };
      },
      authorize: ({ id }) => ({
        targets: [confluencePage(id)],
        summary: id
      }),
      resource: ({ id }) => `page ${id}`,
      async run({ id, position, target: target2 }, session) {
        await confluenceRequest(session.connection, {
          api: "v1",
          method: "PUT",
          path: `/content/${pathSegment2(id)}/move/${position}/${pathSegment2(target2)}`
        });
        session.ctx.report.updated(`page ${id} moved (${position} ${target2})`);
        return { id, position, target: target2 };
      }
    }),
    defineMethod({
      product: "confluence",
      path: "pages.delete",
      risk: "destructive",
      bare: "id",
      options: ["id", "purge"],
      signature: '/** Trashes the page (pages.restore undoes); purge: true deletes for good. */ delete(options: string | { id: string; purge?: boolean }): Promise<{ id: string; title: string | null; status: "trashed" | "purged" }>',
      parse: (options) => {
        if (options.purge !== void 0 && typeof options.purge !== "boolean") {
          throw new Error("purge must be true or false.");
        }
        return {
          id: nonEmptyString2(options.id, "id"),
          purge: options.purge === true
        };
      },
      authorize: ({ id }) => ({
        targets: [confluencePage(id)],
        summary: id
      }),
      resource: ({ id }) => `page ${id}`,
      async run({ id, purge }, session) {
        const connection = session.connection;
        const page = await confluenceRequest(connection, {
          parse: jsonObject,
          path: `/pages/${pathSegment2(id)}`,
          query: { status: ["current", "trashed"] }
        });
        const title = typeof page.title === "string" ? page.title : null;
        if (page.status !== "trashed") {
          await confluenceRequest(connection, {
            method: "DELETE",
            path: `/pages/${pathSegment2(id)}`
          });
        }
        if (purge) {
          try {
            await confluenceRequest(connection, {
              method: "DELETE",
              path: `/pages/${pathSegment2(id)}`,
              query: { purge: true }
            });
          } catch (error) {
            throw partialWriteFailure(
              error,
              `page ${id} is in the trash; retry confluence.pages.delete({ id, purge: true })`
            );
          }
        }
        session.ctx.report.deleted(
          `page ${id}${title ? ` "${title}"` : ""}${purge ? " (purged)" : " (trashed)"}`
        );
        return { id, title, status: purge ? "purged" : "trashed" };
      }
    }),
    defineMethod({
      product: "confluence",
      path: "pages.restore",
      risk: "external_write",
      bare: "id",
      options: ["id"],
      signature: "restore(options: string | { id: string }): Promise<{ id: string; title: string | null; url: string; version: number | null }>",
      parse: (options) => ({ id: nonEmptyString2(options.id, "id") }),
      authorize: ({ id }) => ({
        targets: [confluencePage(id)],
        summary: id
      }),
      resource: ({ id }) => `page ${id}`,
      async run({ id }, session) {
        const connection = session.connection;
        const page = await confluenceRequest(connection, {
          parse: jsonObject,
          path: `/pages/${pathSegment2(id)}`,
          query: { status: "trashed", "body-format": "storage" }
        });
        if (page.status !== "trashed") {
          throw new Error(
            `Page ${id} is not in the trash (status ${String(page.status)}).`
          );
        }
        const version = page.version?.number ?? 1;
        const restored = await confluenceRequest(connection, {
          parse: jsonObject,
          method: "PUT",
          path: `/pages/${pathSegment2(id)}`,
          body: {
            id,
            status: "current",
            title: page.title,
            body: {
              representation: "storage",
              value: page.body?.storage?.value ?? ""
            },
            version: { number: version + 1, message: "Restored" }
          }
        });
        const title = typeof page.title === "string" ? page.title : null;
        session.ctx.report.updated(
          `page ${id}${title ? ` "${title}"` : ""} restored`
        );
        return {
          id,
          title,
          url: pageUrl(connection, { ...restored, id }),
          version: restored.version?.number ?? version + 1
        };
      }
    })
  ];

  // crates/nerve-extensions/js/extensions/atlassian/confluence/comment-methods.ts
  var MAX_LIST_PAGES2 = 5;
  function commentPage(comment) {
    return comment.pageId === void 0 ? [] : [confluencePage(String(comment.pageId))];
  }
  async function findComment(session, id) {
    const connection = session.connection;
    for (const kind of ["footer", "inline"]) {
      try {
        const comment = await confluenceRequest(connection, {
          parse: jsonObject,
          path: `/${kind}-comments/${pathSegment2(id)}`,
          query: { "body-format": "storage" }
        });
        return { kind, comment };
      } catch (error) {
        if (!hasStatus(error, 404)) throw error;
      }
    }
    throw codedError(
      "NOT_FOUND",
      `No Confluence comment ${id}. Use confluence.comments.list(pageId) to find comment ids.`
    );
  }
  function commentStorage(comment) {
    const body = comment.body;
    return typeof body?.storage?.value === "string" ? body.storage.value : "";
  }
  function commentVersion(comment) {
    const number = comment.version?.number;
    return typeof number === "number" ? number : 1;
  }
  async function listComments(connection, session, pageId, want) {
    const found = [];
    for (let start = 0, round = 0; round < MAX_LIST_PAGES2 * 5; round++) {
      const response = await confluenceRequest(connection, {
        api: "v1",
        parse: jsonObject,
        path: `/content/${pathSegment2(pageId)}/child/comment`,
        query: {
          expand: "body.storage,history,extensions.inlineProperties,extensions.resolution,ancestors",
          depth: "all",
          limit: 100,
          start
        }
      });
      const batch = valuesFromConfluenceList(response);
      found.push(...batch);
      start += batch.length;
      if (batch.length < 100) break;
    }
    const comments = [];
    for (const raw of found) {
      const extensions = raw.extensions ?? {};
      const isInline = extensions.location === "inline";
      const resolved = extensions.resolution?.status === "resolved";
      if (want.inline === true && !isInline) continue;
      if (want.inline === false && isInline) continue;
      if (want.resolved !== void 0 && (!isInline || resolved !== want.resolved))
        continue;
      const history = raw.history ?? {};
      const ancestors = Array.isArray(raw.ancestors) ? raw.ancestors : [];
      const parent = ancestors.filter((a) => a.type === "comment").at(-1);
      comments.push({
        id: String(raw.id ?? ""),
        author: history.createdBy?.displayName ?? history.createdBy?.publicName ?? null,
        created: history.createdDate ?? null,
        body: await confluenceStorageToMarkdown(commentStorage(raw)),
        parentId: parent?.id === void 0 ? null : String(parent.id),
        ...isInline ? {
          inline: {
            selection: extensions.inlineProperties?.originalSelection ?? "",
            resolved
          }
        } : {}
      });
    }
    return comments;
  }
  function inlineRecord(value) {
    if (typeof value !== "object" || value === null || Array.isArray(value)) {
      throw new Error("inline must be { text, occurrence? }.");
    }
    return Object.fromEntries(Object.entries(value));
  }
  function parseInline(value) {
    if (value === void 0) return void 0;
    const inline3 = inlineRecord(value);
    const text7 = nonEmptyString2(inline3.text, "inline.text");
    const { occurrence } = inline3;
    if (occurrence !== void 0 && (typeof occurrence !== "number" || !Number.isInteger(occurrence) || occurrence < 1)) {
      throw new Error("inline.occurrence must be a positive integer (1-based).");
    }
    return { text: text7, ...occurrence === void 0 ? {} : { occurrence } };
  }
  var ENTITIES2 = {
    amp: "&",
    lt: "<",
    gt: ">",
    quot: '"',
    apos: "'",
    nbsp: " "
  };
  function stripTags(text7) {
    let previous;
    let current = text7;
    do {
      previous = current;
      current = current.replaceAll(/<[^<>]*>/g, "");
    } while (current !== previous);
    return current.replaceAll(/[<>]/g, "");
  }
  function storageText(storage) {
    return stripTags(
      storage.replaceAll(
        /<\/(?:p|li|h[1-6]|tr|div|ac:task-body)>|<br\s*\/?>/gi,
        "\n"
      )
    ).replaceAll(/&(#x?[0-9a-f]+|[a-z]+);/gi, (match, name) => {
      if (name[0] === "#") {
        const code = name[1].toLowerCase() === "x" ? Number.parseInt(name.slice(2), 16) : Number.parseInt(name.slice(1), 10);
        return Number.isFinite(code) ? String.fromCodePoint(code) : match;
      }
      return ENTITIES2[name.toLowerCase()] ?? match;
    }).replaceAll(/[^\S\n]+/g, " ");
  }
  function resolveInlineSelection(storage, inline3) {
    const page = storageText(storage);
    const needle = inline3.text.replaceAll(/\s+/g, " ");
    let count = 0;
    for (let at = page.indexOf(needle); at >= 0; at = page.indexOf(needle, at + 1))
      count++;
    if (count === 0) {
      throw codedError(
        "NOT_FOUND",
        `Text "${inline3.text}" was not found in the page's rendered text. Use a shorter exact phrase from one paragraph (no Markdown syntax).`
      );
    }
    if (inline3.occurrence === void 0 && count > 1) {
      throw codedError(
        "BAD_REQUEST",
        `Text "${inline3.text}" appears ${count} times; pass inline.occurrence (1-based, 1-${count}) to pick one, or a longer phrase.`
      );
    }
    const occurrence = inline3.occurrence ?? 1;
    if (occurrence > count) {
      throw codedError(
        "BAD_REQUEST",
        `inline.occurrence ${occurrence} is out of range: "${inline3.text}" appears ${count} time${count === 1 ? "" : "s"}.`
      );
    }
    return {
      textSelection: inline3.text,
      textSelectionMatchCount: count,
      textSelectionMatchIndex: occurrence - 1
    };
  }
  var confluenceCommentMethods = [
    defineMethod({
      product: "confluence",
      path: "comments.list",
      risk: "external_read",
      bare: "id",
      options: ["id", "inline", "resolved"],
      signature: "/** Footer and inline comments incl. replies (parentId). inline: true/false limits to one kind; resolved filters inline. */ list(options: string | { id: string; inline?: boolean; resolved?: boolean }): Promise<ConfluenceComment[]>",
      parse: (options) => {
        for (const key of ["inline", "resolved"]) {
          const value = options[key];
          if (value !== void 0 && typeof value !== "boolean") {
            throw new Error(`${key} must be true or false.`);
          }
        }
        if (options.inline === false && options.resolved !== void 0) {
          throw new Error(
            "resolved applies to inline comments; drop inline: false."
          );
        }
        return {
          id: nonEmptyString2(options.id, "id (page id)"),
          inline: options.inline,
          resolved: options.resolved
        };
      },
      authorize: ({ id }) => ({ targets: [confluencePage(id)], summary: id }),
      resource: ({ id }) => `page ${id}`,
      async run({ id, inline: inline3, resolved }, session) {
        return await listComments(session.connection, session, id, {
          inline: inline3,
          resolved
        });
      }
    }),
    defineMethod({
      product: "confluence",
      path: "comments.add",
      risk: "external_write",
      options: ["id", "body", "inline"],
      signature: "/** Footer comment, or with inline: { text, occurrence? } anchored to exact rendered page text (1-based occurrence, required if text repeats). */ add(options: { id: string; body: RichText; inline?: { text: string; occurrence?: number } }): Promise<{ id: string; pageId: string }>",
      parse: (options) => ({
        id: nonEmptyString2(options.id, "id"),
        body: storageBodyOption(options),
        inline: parseInline(options.inline)
      }),
      authorize: ({ id }) => ({
        targets: [confluencePage(id)],
        summary: id
      }),
      resource: ({ id }) => `page ${id}`,
      async run({ id, body, inline: inline3 }, session) {
        const connection = session.connection;
        let request;
        if (inline3) {
          const page = await confluenceRequest(connection, {
            parse: jsonObject,
            path: `/pages/${pathSegment2(id)}`,
            query: { "body-format": "storage" }
          });
          const storage = page.body?.storage?.value;
          const selection = resolveInlineSelection(
            typeof storage === "string" ? storage : "",
            inline3
          );
          request = {
            path: "/inline-comments",
            body: {
              pageId: id,
              body: { representation: "storage", value: body },
              inlineCommentProperties: selection
            }
          };
        } else {
          request = {
            path: "/footer-comments",
            body: {
              pageId: id,
              body: { representation: "storage", value: body }
            }
          };
        }
        const created = await confluenceRequest(connection, {
          parse: jsonObject,
          method: "POST",
          path: request.path,
          body: request.body
        });
        const commentId = String(created.id ?? "");
        session.ctx.report.created(`confluence comment ${commentId}`);
        return { id: commentId, pageId: id };
      }
    }),
    defineMethod({
      product: "confluence",
      path: "comments.update",
      risk: "external_write",
      options: ["id", "body"],
      signature: `update(options: { id: string; body: RichText }): Promise<{ id: string }>`,
      parse: (options) => ({
        id: nonEmptyString2(options.id, "id"),
        body: storageBodyOption(options)
      }),
      resource: ({ id }) => `comment ${id}`,
      async run({ id, body }, session, ctx) {
        const { kind, comment } = await findComment(session, id);
        await authorizeLookedUp(ctx, {
          operation: "confluence.comments.update",
          targets: [confluenceComment(id), ...commentPage(comment)],
          risk: "external_write"
        });
        await confluenceRequest(session.connection, {
          method: "PUT",
          path: `/${kind}-comments/${pathSegment2(id)}`,
          body: {
            version: { number: commentVersion(comment) + 1 },
            body: { representation: "storage", value: body }
          }
        });
        session.ctx.report.updated(`confluence comment ${id}`);
        return { id };
      }
    }),
    defineMethod({
      product: "confluence",
      path: "comments.delete",
      risk: "destructive",
      bare: "id",
      options: ["id"],
      signature: "/** Also deletes replies. */ delete(options: string | { id: string }): Promise<{ id: string }>",
      parse: (options) => ({ id: nonEmptyString2(options.id, "id") }),
      resource: ({ id }) => `comment ${id}`,
      async run({ id }, session, ctx) {
        const { kind, comment } = await findComment(session, id);
        await authorizeLookedUp(ctx, {
          operation: "confluence.comments.delete",
          targets: [confluenceComment(id), ...commentPage(comment)],
          risk: "destructive"
        });
        await confluenceRequest(session.connection, {
          method: "DELETE",
          path: `/${kind}-comments/${pathSegment2(id)}`
        });
        session.ctx.report.deleted(`confluence comment ${id}`);
        return { id };
      }
    }),
    defineMethod({
      product: "confluence",
      path: "comments.reply",
      risk: "external_write",
      options: ["id", "body"],
      signature: `/** id is the parent comment. */ reply(options: { id: string; body: RichText }): Promise<{ id: string; parentId: string }>`,
      parse: (options) => ({
        id: nonEmptyString2(options.id, "id (parent comment id)"),
        body: storageBodyOption(options)
      }),
      resource: ({ id }) => `comment ${id}`,
      async run({ id, body }, session, ctx) {
        const { kind, comment } = await findComment(session, id);
        await authorizeLookedUp(ctx, {
          operation: "confluence.comments.reply",
          targets: [confluenceComment(id), ...commentPage(comment)],
          risk: "external_write"
        });
        const created = await confluenceRequest(session.connection, {
          parse: jsonObject,
          method: "POST",
          path: `/${kind}-comments`,
          body: {
            parentCommentId: id,
            body: { representation: "storage", value: body }
          }
        });
        const replyId = String(created.id ?? "");
        session.ctx.report.created(`confluence comment ${replyId}`);
        return { id: replyId, parentId: id };
      }
    }),
    defineMethod({
      product: "confluence",
      path: "comments.resolve",
      risk: "external_write",
      bare: "id",
      options: ["id", "resolved"],
      signature: "/** Resolves (default) or reopens an inline comment. */ resolve(options: string | { id: string; resolved?: boolean }): Promise<{ id: string; resolved: boolean }>",
      parse: (options) => {
        if (options.resolved !== void 0 && typeof options.resolved !== "boolean") {
          throw new Error("resolved must be true or false.");
        }
        return {
          id: nonEmptyString2(options.id, "id"),
          resolved: options.resolved !== false
        };
      },
      resource: ({ id }) => `comment ${id}`,
      async run({ id, resolved }, session, ctx) {
        const connection = session.connection;
        let comment;
        try {
          comment = await confluenceRequest(connection, {
            parse: jsonObject,
            path: `/inline-comments/${pathSegment2(id)}`,
            query: { "body-format": "storage" }
          });
        } catch (error) {
          if (hasStatus(error, 404)) {
            throw codedError(
              "NOT_FOUND",
              `No inline comment ${id}; only inline comments can be resolved (footer comments have no resolution). Use confluence.comments.list({ id: pageId, inline: true }).`
            );
          }
          throw error;
        }
        await authorizeLookedUp(ctx, {
          operation: "confluence.comments.resolve",
          targets: [confluenceComment(id), ...commentPage(comment)],
          risk: "external_write"
        });
        await confluenceRequest(connection, {
          method: "PUT",
          path: `/inline-comments/${pathSegment2(id)}`,
          body: {
            version: { number: commentVersion(comment) + 1 },
            body: { representation: "storage", value: commentStorage(comment) },
            resolved
          }
        });
        session.ctx.report.updated(`confluence comment ${id}`);
        return { id, resolved };
      }
    })
  ];

  // crates/nerve-extensions/js/extensions/atlassian/shared/paging.ts
  async function collectPages(options) {
    const items = [];
    let more = false;
    while (items.length < options.limit) {
      const page = await options.fetchPage({
        count: Math.min(options.pageSize, options.limit - items.length),
        collected: items.length
      });
      const room = options.limit - items.length;
      items.push(...page.items.slice(0, room));
      more = page.more || page.items.length > room;
      if (!page.more || page.items.length === 0) break;
    }
    return { items, more: more && items.length >= options.limit };
  }
  function limitNote(method2, limit, max, noun, narrow) {
    return `${method2} stopped at limit ${limit}; more ${noun} match. Raise limit (max ${max}) or narrow ${narrow}.`;
  }

  // crates/nerve-extensions/js/extensions/atlassian/confluence/methods.ts
  var DEFAULT_PAGE_LIMIT = 50;
  var MAX_PAGE_LIMIT = 250;
  function escapeCql(value) {
    return value.replaceAll("\\", "\\\\").replaceAll('"', '\\"');
  }
  function labelNames(value) {
    return valuesFromConfluenceList(value).flatMap((item) => {
      const name = item?.name;
      return typeof name === "string" ? [name] : [];
    });
  }
  function splitOrderBy(cql) {
    let quote = "";
    let at = -1;
    for (let i = 0; i < cql.length; i += 1) {
      const char = cql[i];
      if (quote) {
        if (char === "\\") i += 1;
        else if (char === quote) quote = "";
      } else if (char === '"' || char === "'") quote = char;
      else if (/^order\s+by\b/i.test(cql.slice(i)) && !/\w/.test(cql[i - 1] ?? ""))
        at = i;
    }
    return at < 0 ? { filter: cql.trim(), orderBy: void 0 } : { filter: cql.slice(0, at).trim(), orderBy: cql.slice(at).trim() };
  }
  var confluenceMethods = [
    defineMethod({
      product: "confluence",
      path: "spaces.search",
      risk: "external_read",
      bare: "query",
      options: ["query"],
      signature: "/** Contains match on key or name. */ search(options?: string | { query?: string }): Promise<Space[]>",
      parse: (options) => optionalText(options.query)?.trim() ?? "",
      authorize: (query) => ({ targets: [], summary: query || "all spaces" }),
      resource: () => "Confluence spaces",
      async run(query, session) {
        const connection = session.connection;
        return (await listSpaces(session, query)).map((space) => ({
          ...space,
          type: space.type ?? null,
          url: `${connection.siteUrl}/wiki/spaces/${space.key}`
        }));
      }
    }),
    defineMethod({
      product: "confluence",
      path: "pages.search",
      risk: "external_read",
      bare: "cql",
      options: ["cql", "space", "title", "limit"],
      signature: "/** Needs cql, space or title (contains); ANDed. cql may end with ORDER BY. limit default 50, max 250. */ search(options: string | { cql?: string; space?: string; title?: string; limit?: number }): Promise<PageSummary[]>",
      parse: (options) => {
        const space = optionalText(options.space);
        const title = optionalText(options.title);
        const { filter: explicitCql, orderBy } = splitOrderBy(
          optionalText(options.cql) ?? ""
        );
        const parts = explicitCql ? [`(${explicitCql})`] : ["type = page"];
        if (space) parts.push(`space = "${escapeCql(space)}"`);
        if (title) parts.push(`title ~ "${escapeCql(title)}"`);
        if (parts.length === 1 && !explicitCql) {
          throw new Error("Provide at least one of cql, space or title.");
        }
        return {
          cql: parts.join(" AND ") + (orderBy ? ` ${orderBy}` : ""),
          limit: clampInt(options.limit, DEFAULT_PAGE_LIMIT, 1, MAX_PAGE_LIMIT),
          space,
          title
        };
      },
      authorize: ({ cql, space }) => ({
        targets: space ? [confluenceSpace(space)] : [],
        summary: cql
      }),
      resource: () => "this Confluence search",
      async run({ cql, limit }, session, ctx) {
        const connection = session.connection;
        let start = 0;
        const { items, more } = await collectPages({
          limit,
          pageSize: 100,
          fetchPage: async ({ count }) => {
            const response = await confluenceRequest(connection, {
              api: "v1",
              parse: jsonObject,
              path: "/content/search",
              query: {
                cql,
                limit: count,
                start,
                expand: "space,version,ancestors"
              }
            });
            const results = valuesFromConfluenceList(response);
            start += results.length;
            const links = response._links;
            return {
              items: results.map((page) => {
                const ancestors = Array.isArray(page.ancestors) ? page.ancestors : [];
                return {
                  id: String(page.id ?? ""),
                  title: page.title ?? null,
                  space: page.space?.key ?? null,
                  url: pageUrl(connection, page),
                  updated: page.version?.when ?? null,
                  parentId: ancestors.at(-1)?.id ?? null
                };
              }),
              more: Boolean(links?.next)
            };
          }
        });
        if (more) {
          ctx.report.note(
            limitNote(
              "confluence.pages.search",
              limit,
              MAX_PAGE_LIMIT,
              "pages",
              "the search"
            )
          );
        }
        return items;
      }
    }),
    defineMethod({
      product: "confluence",
      path: "pages.get",
      risk: "external_read",
      bare: "id",
      options: ["id", "space", "title", "body", "children"],
      signature: '/** By id or exact title (space defaults to the configured one). body "markdown" (default) is read-only (@Name, - [ ], [drawio macro: name] placeholders); to edit use "storage". */ get(options: string | ({ id: string } | { space?: string; title: string }) & { body?: "markdown" | "storage" | false; children?: boolean }): Promise<Page>',
      parse: (options) => {
        const id = options.id === void 0 ? void 0 : nonEmptyString2(options.id, "id");
        const title = id ? void 0 : nonEmptyString2(options.title, "title (or id)");
        const body = options.body === void 0 ? "markdown" : options.body;
        if (body !== false && body !== "markdown" && body !== "storage") {
          throw new Error('body must be "markdown", "storage" or false.');
        }
        return {
          id,
          space: optionalText(options.space),
          title,
          body,
          children: options.children === true
        };
      },
      // By title there is no page id yet: the target is the space searched.
      authorize: ({ id, space, title }) => ({
        targets: id ? [confluencePage(id)] : space ? [confluenceSpace(space)] : [],
        summary: id ?? `${space ?? "default space"}/${title}`
      }),
      resource: ({ id, title }) => id ? `page ${id}` : `page "${title}"`,
      async run({ id, space, title, body, children: children2 }, session) {
        const connection = session.connection;
        let pageId = id;
        if (!pageId) {
          const { spaceId: spaceId2, spaceKey } = await resolveSpace(session, space);
          const found = await confluenceRequest(connection, {
            parse: jsonObject,
            path: "/pages",
            query: { "space-id": spaceId2, title, limit: 1 }
          });
          const first = valuesFromConfluenceList(found)[0];
          if (!first?.id) {
            throw codedError(
              "NOT_FOUND",
              `No Confluence page titled "${title}" in space ${spaceKey ?? space ?? "(default)"}. Use confluence.pages.search({ title }) to find similar titles.`
            );
          }
          pageId = String(first.id);
        }
        const page = await confluenceRequest(connection, {
          parse: jsonObject,
          path: `/pages/${pathSegment2(pageId)}`,
          query: {
            "body-format": body === false ? void 0 : "storage",
            "include-labels": true,
            "include-version": true
          }
        });
        const spaceId = page.spaceId === void 0 ? void 0 : String(page.spaceId);
        const keys = spaceId ? await session.spaceKeys([spaceId]) : /* @__PURE__ */ new Map();
        const storage = page.body?.storage?.value;
        const result = {
          ...compactPage(connection, page),
          space: (spaceId && keys.get(spaceId)) ?? spaceId ?? null,
          updated: page.version?.createdAt ?? null,
          parentId: page.parentId ?? null,
          labels: labelNames(page.labels)
        };
        if (body !== false) {
          const xml = typeof storage === "string" ? storage : "";
          result.body = body === "storage" ? xml : await pageMarkdown(session, xml);
        }
        if (children2) {
          const response = await confluenceRequest(connection, {
            path: `/pages/${pathSegment2(pageId)}/direct-children`,
            query: { limit: 100 }
          }).catch(
            orWhenUnsupported(
              () => confluenceRequest(connection, {
                path: `/pages/${pathSegment2(pageId)}/children`,
                query: { limit: 100 }
              })
            )
          );
          result.children = valuesFromConfluenceList(response).map((child) => ({
            id: String(child.id ?? ""),
            title: child.title ?? null
          }));
        }
        return result;
      }
    }),
    ...confluencePageWriteMethods,
    defineMethod({
      product: "confluence",
      path: "attachments.upload",
      risk: "external_write",
      options: ["id", "file", "filename", "comment"],
      signature: "/** Same filename replaces. SVG rejected; max 100 MB. */ upload(options: { id: string; file: FileHandle; filename?: string; comment?: string }): Promise<AttachmentInfo>",
      parse: (options) => ({
        id: nonEmptyString2(options.id, "id"),
        spec: parseAttachmentSpec({
          file: options.file,
          filename: options.filename,
          comment: options.comment
        })
      }),
      authorize: ({ id, spec }) => ({
        targets: [confluencePage(id)],
        summary: `${id} ← ${spec.filename ?? spec.file}`
      }),
      authorizeAlso: ({ spec }) => attachmentReadAuthorizations([spec]),
      resource: ({ id }) => `page ${id}`,
      async run({ id, spec }, session) {
        return await uploadAttachment2(
          session,
          id,
          await loadAttachment(spec, session),
          spec.comment
        );
      }
    }),
    ...confluenceAttachmentMethods,
    ...confluenceCommentMethods,
    ...confluenceExtraMethods,
    definePositionalMethod({
      product: "confluence",
      path: "request",
      risk: "destructive",
      riskFromArgs: true,
      maxArgs: 4,
      signature: '/** Path under /wiki/api/v2/ or /wiki/rest/api/; binary returns a FileHandle. Page bodies: use pages.create/update. */ request(method: "GET" | "POST" | "PUT" | "PATCH" | "DELETE", path: string, body?: unknown, query?: Record<string, string | number | boolean | string[]>): Promise<unknown>',
      parse: ([method2, path, body, query]) => {
        const verb = rawMethod(method2);
        if (verb !== "GET" && usesAtlasDocFormat(body)) {
          throw new Error(
            'atlas_doc_format bodies are not supported. Write pages with confluence.pages.create/update and storage.* (representation "storage").'
          );
        }
        return { method: verb, path, body, query };
      },
      // GET is an external read. Anything else cannot be analysed and counts as
      // destructive; a rule matching the method and path can still allow it.
      authorize: ({ method: method2, path }) => ({
        risk: method2 === "GET" ? "external_read" : "destructive",
        targets: [rawRequest("confluence", `${method2} ${String(path)}`)],
        summary: `${method2} ${String(path)}`
      }),
      resource: ({ path }) => String(path),
      async run({ method: method2, path, body, query }, session) {
        return await confluenceRawRequest(session.connection, {
          method: method2,
          path,
          body,
          query,
          binary: { base: "confluence-response" }
        });
      }
    })
  ];
  function usesAtlasDocFormat(body) {
    const inner = body?.body;
    return body?.representation === "atlas_doc_format" || inner?.representation === "atlas_doc_format";
  }

  // crates/nerve-extensions/js/extensions/atlassian/jira/session.ts
  var _fields;
  var _JiraSession = class _JiraSession {
    constructor(ctx, connection) {
      __publicField(this, "ctx", ctx);
      __publicField(this, "connection", connection);
      __privateAdd(this, _fields);
    }
    static async create(ctx) {
      return new _JiraSession(ctx, await jiraConnection(ctx));
    }
    /** Jira field list, loaded once per script run. */
    fields() {
      return __privateGet(this, _fields) ?? __privateSet(this, _fields, jiraRequest(this.connection, {
        parse: jsonArray,
        path: "/field"
      }).then(
        (raw) => raw.map((item) => {
          const field2 = item ?? {};
          const schema = field2.schema ?? {};
          const text7 = (value) => typeof value === "string" ? value : null;
          return {
            id: String(field2.id ?? ""),
            name: String(field2.name ?? ""),
            custom: field2.custom === true,
            type: text7(schema.type),
            items: text7(schema.items),
            kind: text7(schema.custom) ?? text7(schema.system)
          };
        })
      ));
    }
  };
  _fields = new WeakMap();
  var JiraSession = _JiraSession;

  // crates/nerve-extensions/js/extensions/atlassian/jira/methods.ts
  var import_extension_api13 = __toESM(require_extension_api(), 1);

  // crates/nerve-extensions/js/extensions/atlassian/jira/format.ts
  var JIRA_TEXT_FIELD_MAX_CHARS = 300;
  function summarizeJiraUser(value) {
    if (!value || typeof value !== "object") return void 0;
    const record5 = value;
    const accountId = stringField2(record5.accountId);
    if (!accountId) return void 0;
    return compactRecord2({
      accountId,
      displayName: truncateField2(displayNameOf(record5)),
      emailAddress: truncateField2(stringField2(record5.emailAddress)),
      active: typeof record5.active === "boolean" ? record5.active : void 0,
      accountType: truncateField2(stringField2(record5.accountType))
    });
  }
  function nameOf(value) {
    if (!value || typeof value !== "object") return void 0;
    const name = value.name;
    return typeof name === "string" ? name : void 0;
  }
  function truncateField2(value) {
    if (value === void 0) return void 0;
    const normalized = value.replace(/\s+/g, " ").trim();
    if (normalized.length <= JIRA_TEXT_FIELD_MAX_CHARS) return normalized;
    return `${normalized.slice(0, JIRA_TEXT_FIELD_MAX_CHARS - 1)}…`;
  }
  function stringField2(value) {
    return typeof value === "string" && value.length > 0 ? value : void 0;
  }
  function displayNameOf(value) {
    if (!value || typeof value !== "object") return void 0;
    const record5 = value;
    return typeof record5.displayName === "string" ? record5.displayName : nameOf(value);
  }
  function compactRecord2(record5) {
    return Object.fromEntries(
      Object.entries(record5).filter(([, value]) => value !== void 0)
    );
  }

  // crates/nerve-extensions/js/extensions/atlassian/jira/users.ts
  var parseUsers = oneOf(
    jsonArray,
    objectWithFields({ values: isArray })
  );
  async function searchJiraUsers(connection, options) {
    const commonQuery = { query: options.query, maxResults: options.maxResults };
    if (options.issueKey) {
      return jiraRequest(connection, {
        parse: parseUsers,
        path: "/user/assignable/search",
        query: { ...commonQuery, issueKey: options.issueKey }
      });
    }
    if (options.projectKey) {
      return jiraRequest(connection, {
        parse: parseUsers,
        path: "/user/assignable/search",
        query: { ...commonQuery, project: options.projectKey }
      });
    }
    return jiraRequest(connection, {
      parse: parseUsers,
      path: "/user/search",
      query: {
        ...commonQuery,
        includeInactive: options.includeInactive === true
      }
    });
  }
  function jiraUsersFromResponse(response) {
    if (Array.isArray(response)) return response;
    return Array.isArray(response.values) ? response.values : [];
  }
  async function findAssignableUser(connection, query, options) {
    const data = await searchJiraUsers(connection, {
      query,
      projectKey: options.projectKey,
      issueKey: options.issueKey,
      maxResults: 10
    });
    const users = jiraUsersFromResponse(data).flatMap((user) => {
      const summary = summarizeJiraUser(user);
      return summary ? [summary] : [];
    });
    const activeUsers = users.filter((user) => user.active !== false);
    const exact = activeUsers.filter(
      (user) => normalize2(user.displayName ?? "") === normalize2(query) || normalize2(user.emailAddress ?? "") === normalize2(query) || user.accountId === query
    );
    const candidates = exact.length > 0 ? exact : activeUsers;
    return {
      user: candidates.length === 1 ? candidates[0] : void 0,
      candidates
    };
  }
  function normalize2(value) {
    return value.trim().toLowerCase();
  }

  // crates/nerve-extensions/js/extensions/atlassian/jira/adf-markdown.ts
  function adfToMarkdown(doc) {
    if (typeof doc === "string") return doc;
    if (!isNode(doc)) return "";
    return blocks(children(doc), "").replace(/\n{3,}/g, "\n\n").trim();
  }
  function isNode(value) {
    return Boolean(value) && typeof value === "object" && !Array.isArray(value);
  }
  function children(node) {
    return Array.isArray(node.content) ? node.content.filter(isNode) : [];
  }
  function blocks(nodes, prefix) {
    const rendered = nodes.map((node) => block(node)).filter((text7) => text7.length > 0);
    return rendered.join("\n\n").split("\n").map((line) => line.length > 0 ? prefix + line : line).join("\n");
  }
  function block(node) {
    const kids = children(node);
    switch (node.type) {
      case "doc":
        return blocks(kids, "");
      case "paragraph":
        return escapeBlockStarts(inline(kids));
      case "heading": {
        const level = Math.min(6, Math.max(1, Number(node.attrs?.level) || 1));
        return `${"#".repeat(level)} ${inline(kids)}`;
      }
      case "bulletList":
      case "orderedList":
        return list(node);
      case "taskList":
      case "blockTaskList":
        return taskList(node);
      case "codeBlock": {
        const language = typeof node.attrs?.language === "string" ? node.attrs.language : "";
        const text7 = kids.map(plainText).join("");
        const fence = "`".repeat(Math.max(3, longestBacktickRun(text7) + 1));
        return `${fence}${language}
${text7}
${fence}`;
      }
      case "blockquote":
        return blocks(kids, "> ");
      case "panel":
        return blocks(kids, "> ");
      case "rule":
        return "---";
      case "table":
        return table(kids);
      case "mediaSingle":
        return kids.map((kid) => media(kid, true)).filter(Boolean).join("\n");
      case "mediaGroup":
        return kids.map((kid) => media(kid, false)).filter(Boolean).join("\n");
      case "media":
        return media(node, false);
      case "expand":
      case "nestedExpand": {
        const title = node.attrs?.title;
        const body = blocks(kids, "");
        return typeof title === "string" && title ? `**${title}**

${body}` : body;
      }
      default:
        return isInlineType(node.type) ? inline([node]) : fallback(node);
    }
  }
  function media(node, image) {
    const alt = node.attrs?.alt;
    if (typeof alt === "string" && alt) {
      return image ? `![](${alt.replaceAll(" ", "%20")})` : `[attachment: ${alt}]`;
    }
    const id = node.attrs?.id;
    return typeof id === "string" ? `[attachment: ${id}]` : "";
  }
  function fallback(node) {
    const kids = children(node);
    if (kids.length === 0) return typeof node.text === "string" ? node.text : "";
    return kids.every((kid) => isInlineType(kid.type)) ? inline(kids) : blocks(kids, "");
  }
  function isInlineType(type) {
    return type === "text" || type === "hardBreak" || type === "mention" || type === "emoji" || type === "inlineCard" || type === "status" || type === "date" || type === "mediaInline";
  }
  function taskList(node) {
    return children(node).map((item) => {
      if (item.type === "taskList")
        return taskList(item).split("\n").map((line) => `  ${line}`).join("\n");
      const done = item.attrs?.state === "DONE" ? "x" : " ";
      return `- [${done}] ${inline(children(item))}`;
    }).join("\n");
  }
  function list(node) {
    const ordered = node.type === "orderedList";
    const start = Number(node.attrs?.order) || 1;
    return children(node).map((item, index) => {
      const marker = ordered ? `${start + index}. ` : "- ";
      const indent = " ".repeat(marker.length);
      const body = blocks(children(item), "").split("\n").map(
        (line, lineIndex) => lineIndex === 0 ? marker + line : line ? indent + line : line
      ).join("\n");
      return body.replace(/\n\n(\s*(?:- |\d+\. ))/g, "\n$1");
    }).join("\n");
  }
  function escapeTableCell(text7) {
    return text7.replace(
      /(\\*)\|/g,
      (_match, slashes) => `${slashes}${slashes}\\|`
    );
  }
  function table(rows) {
    const cells = rows.filter((row) => row.type === "tableRow").map(
      (row) => children(row).map(
        (cell) => escapeTableCell(blocks(children(cell), "")).replace(/\n+/g, "<br>")
      )
    );
    if (cells.length === 0) return "";
    const width = Math.max(...cells.map((row) => row.length));
    const pad = (row) => `| ${Array.from({ length: width }, (_, i) => row[i] ?? "").join(" | ")} |`;
    const [header, ...body] = cells;
    return [
      pad(header),
      `| ${Array.from({ length: width }, () => "---").join(" | ")} |`,
      ...body.map(pad)
    ].join("\n");
  }
  function inline(nodes) {
    return nodes.map(inlineNode).join("");
  }
  function inlineNode(node) {
    switch (node.type) {
      case "text": {
        const text7 = typeof node.text === "string" ? node.text : "";
        const code = node.marks?.some((mark) => mark.type === "code");
        return applyMarks(code ? text7 : escapeText(text7), node.marks);
      }
      case "hardBreak":
        return "  \n";
      case "mention": {
        const text7 = node.attrs?.text;
        return typeof text7 === "string" && text7 ? text7 : `@${String(node.attrs?.id ?? "unknown")}`;
      }
      case "emoji":
        return String(node.attrs?.text ?? node.attrs?.shortName ?? "");
      case "inlineCard": {
        const url = node.attrs?.url;
        return typeof url === "string" ? `<${url}>` : "";
      }
      case "status":
        return `[${String(node.attrs?.text ?? "")}]`;
      case "date": {
        const ts = Number(node.attrs?.timestamp);
        return Number.isFinite(ts) ? new Date(ts).toISOString().slice(0, 10) : "";
      }
      default:
        return fallback(node);
    }
  }
  function escapeText(text7) {
    return text7.replace(/[\\`*_[\]~<]/g, "\\$&");
  }
  function escapeBlockStarts(text7) {
    return text7.replace(
      /^(?:(#{1,6})(?=\s)|(>)|([-+])(?=\s|--)|(\d+)([.)])(?=\s))/gm,
      (_match, hashes, quote, bullet, digits, delimiter) => hashes ? `\\${hashes}` : quote ? "\\>" : bullet ? `\\${bullet}` : `${digits}\\${delimiter}`
    );
  }
  function longestBacktickRun(text7) {
    return Math.max(0, ...(text7.match(/`+/g) ?? []).map((run) => run.length));
  }
  function applyMarks(text7, marks) {
    if (!marks || marks.length === 0 || text7.length === 0) return text7;
    let out = text7;
    for (const mark of marks) {
      switch (mark.type) {
        case "code":
          out = codeSpan(out);
          break;
        case "strong":
          out = wrap(out, "**");
          break;
        case "em":
          out = wrap(out, "*");
          break;
        case "strike":
          out = wrap(out, "~~");
          break;
        case "link": {
          const href = mark.attrs?.href;
          if (typeof href === "string") out = `[${out}](${href})`;
          break;
        }
        default:
          break;
      }
    }
    return out;
  }
  function codeSpan(text7) {
    const delimiter = "`".repeat(longestBacktickRun(text7) + 1);
    const pad = /^[` ]|[` ]$/.test(text7) && text7.trim() ? " " : "";
    return `${delimiter}${pad}${text7}${pad}${delimiter}`;
  }
  function wrap(text7, marker) {
    const match = /^(\s*)([\s\S]*?)(\s*)$/.exec(text7);
    if (!match || !match[2]) return text7;
    return `${match[1]}${marker}${match[2]}${marker}${match[3]}`;
  }
  function plainText(node) {
    if (typeof node.text === "string") return node.text;
    if (node.type === "hardBreak") return "\n";
    return children(node).map(plainText).join("");
  }

  // crates/nerve-extensions/js/extensions/atlassian/jira/issue.ts
  var STANDARD_FIELD_IDS = [
    "summary",
    "status",
    "issuetype",
    "priority",
    "assignee",
    "reporter",
    "created",
    "updated",
    "resolution",
    "labels",
    "components",
    "fixVersions",
    "parent",
    "description"
  ];
  var STRUCTURED_FIELD_IDS = [
    "comment",
    "attachment",
    "issuelinks",
    "subtasks",
    "worklog",
    "timetracking"
  ];
  var STANDARD_ALIASES = {
    comments: "comment",
    attachments: "attachment",
    links: "issuelinks",
    "linked issues": "issuelinks",
    worklogs: "worklog",
    "time tracking": "timetracking",
    ...Object.fromEntries(STRUCTURED_FIELD_IDS.map((id) => [id, id])),
    type: "issuetype",
    "issue type": "issuetype",
    issuetype: "issuetype",
    "fix versions": "fixVersions",
    "fix version/s": "fixVersions",
    fixversions: "fixVersions",
    ...Object.fromEntries(
      STANDARD_FIELD_IDS.map((id) => [id.toLowerCase(), id])
    )
  };
  var DEFAULT_SEARCH_FIELDS = STANDARD_FIELD_IDS.filter((id) => id !== "description");
  var DEFAULT_GET_FIELDS = STANDARD_FIELD_IDS;
  async function resolveFieldSelection(requested, loadFields) {
    const selection = /* @__PURE__ */ new Map();
    let catalog;
    for (const token of requested) {
      const text7 = token.trim();
      if (!text7) continue;
      const lowered = text7.toLowerCase();
      const standard = Object.hasOwn(STANDARD_ALIASES, lowered) ? STANDARD_ALIASES[lowered] : void 0;
      if (standard) {
        selection.set(standard, { id: standard, key: standard });
        continue;
      }
      if (/^customfield_\d+$/i.test(text7)) {
        selection.set(text7, { id: text7, key: text7 });
        continue;
      }
      catalog ?? (catalog = await loadFields());
      const lower = text7.toLowerCase();
      const matches = catalog.filter(
        (field2) => field2.name.toLowerCase() === lower || field2.id === text7
      );
      if (matches.length === 0) {
        const close = closeMatches(
          text7,
          catalog.map((field2) => field2.name)
        );
        throw new Error(
          `Unknown Jira field "${text7}".${close.length ? ` Did you mean: ${close.map((name) => `"${name}"`).join(", ")}?` : ""} Use jira.fields.list() to see all field names and ids.`
        );
      }
      if (matches.length > 1) {
        throw new Error(
          `Jira field name "${text7}" is ambiguous (${matches.map((field2) => field2.id).join(", ")}); use an id.`
        );
      }
      const match = matches[0];
      selection.set(match.id, { id: match.id, key: text7 });
    }
    return [...selection.values()];
  }
  function defaultSelection(ids) {
    return ids.map((id) => ({ id, key: id }));
  }
  function flattenIssue(raw, siteUrl, selection) {
    const issue = asRecord2(raw);
    const fields = asRecord2(issue.fields);
    const key = String(issue.key ?? "");
    const out = {
      key,
      id: String(issue.id ?? ""),
      url: `${siteUrl}/browse/${key}`
    };
    for (const { id, key: outKey } of selection) {
      const value = fields[id];
      switch (id) {
        case "status": {
          const status = asRecord2(value);
          out.status = stringOrNull(status.name);
          out.statusCategory = stringOrNull(asRecord2(status.statusCategory).name);
          break;
        }
        case "issuetype":
          out.type = nameOf2(value);
          break;
        case "priority":
        case "resolution":
          out[id] = nameOf2(value);
          break;
        case "assignee":
        case "reporter":
          out[id] = userOf(value);
          break;
        case "components":
        case "fixVersions":
          out[id] = Array.isArray(value) ? value.map((item) => nameOf2(item)).filter(Boolean) : [];
          break;
        case "labels":
          out.labels = Array.isArray(value) ? value : [];
          break;
        case "parent": {
          const parent = asRecord2(value);
          out.parent = parent.key ? {
            key: String(parent.key),
            summary: stringOrNull(asRecord2(parent.fields).summary)
          } : null;
          break;
        }
        case "description":
          out.description = value ? adfToMarkdown(value) : null;
          break;
        case "comment":
          out.comment = commentsOf(value);
          break;
        case "attachment":
          out.attachment = arrayOf(value).map((raw2) => {
            const item = asRecord2(raw2);
            return {
              id: stringOrNull(item.id),
              filename: stringOrNull(item.filename),
              size: typeof item.size === "number" ? item.size : null,
              mediaType: stringOrNull(item.mimeType)
            };
          });
          break;
        case "issuelinks":
          out.issuelinks = arrayOf(value).map((raw2) => {
            const link = asRecord2(raw2);
            const outward = asRecord2(link.outwardIssue).key !== void 0;
            const other = asRecord2(
              outward ? link.outwardIssue : link.inwardIssue
            );
            return {
              id: stringOrNull(link.id),
              type: stringOrNull(asRecord2(link.type).name),
              direction: outward ? "outward" : "inward",
              key: stringOrNull(other.key),
              summary: stringOrNull(asRecord2(other.fields).summary)
            };
          });
          break;
        case "subtasks":
          out.subtasks = arrayOf(value).map((raw2) => {
            const task = asRecord2(raw2);
            const fields2 = asRecord2(task.fields);
            return {
              key: stringOrNull(task.key),
              summary: stringOrNull(fields2.summary),
              status: nameOf2(fields2.status)
            };
          });
          break;
        case "worklog":
          out.worklog = arrayOf(asRecord2(value).worklogs).map(simplifyWorklog);
          break;
        case "timetracking": {
          const tracking = asRecord2(value);
          out.timetracking = {
            originalEstimate: stringOrNull(tracking.originalEstimate),
            remainingEstimate: stringOrNull(tracking.remainingEstimate),
            timeSpent: stringOrNull(tracking.timeSpent),
            originalEstimateSeconds: numberOrNull(
              tracking.originalEstimateSeconds
            ),
            remainingEstimateSeconds: numberOrNull(
              tracking.remainingEstimateSeconds
            ),
            timeSpentSeconds: numberOrNull(tracking.timeSpentSeconds)
          };
          break;
        }
        case "summary":
        case "created":
        case "updated":
          out[id] = value ?? null;
          break;
        default:
          out[outKey] = simplifyValue(value);
      }
    }
    return out;
  }
  function userOf(value) {
    const user = asRecord2(value);
    if (!user.accountId && !user.displayName) return null;
    return {
      name: stringOrNull(user.displayName),
      email: stringOrNull(user.emailAddress),
      accountId: stringOrNull(user.accountId)
    };
  }
  function simplifyValue(value) {
    if (value === null || value === void 0) return null;
    if (Array.isArray(value)) return value.map(simplifyValue);
    if (typeof value !== "object") return value;
    const record5 = value;
    if (record5.type === "doc") return adfToMarkdown(record5);
    if (typeof record5.value === "string") {
      const child = asRecord2(record5.child);
      return typeof child.value === "string" ? `${record5.value} / ${child.value}` : record5.value;
    }
    if (typeof record5.displayName === "string") return record5.displayName;
    if (typeof record5.name === "string") return record5.name;
    return value;
  }
  function simplifyWorklog(raw) {
    const entry = asRecord2(raw);
    return {
      id: stringOrNull(entry.id),
      author: userOf(entry.author)?.name ?? null,
      started: stringOrNull(entry.started),
      timeSpent: stringOrNull(entry.timeSpent),
      timeSpentSeconds: typeof entry.timeSpentSeconds === "number" ? entry.timeSpentSeconds : null,
      comment: entry.comment ? adfToMarkdown(entry.comment) : null
    };
  }
  function simplifyComment(raw) {
    const comment = asRecord2(raw);
    return {
      id: stringOrNull(comment.id),
      author: userOf(comment.author)?.name ?? null,
      created: stringOrNull(comment.created),
      body: adfToMarkdown(comment.body)
    };
  }
  function commentsOf(value) {
    return arrayOf(asRecord2(value).comments).map(simplifyComment);
  }
  function arrayOf(value) {
    return Array.isArray(value) ? value : [];
  }
  function numberOrNull(value) {
    return typeof value === "number" ? value : null;
  }
  function nameOf2(value) {
    return stringOrNull(asRecord2(value).name);
  }
  function stringOrNull(value) {
    return typeof value === "string" ? value : null;
  }
  function asRecord2(value) {
    return value && typeof value === "object" && !Array.isArray(value) ? value : {};
  }

  // crates/nerve-extensions/js/extensions/atlassian/shared/compare.ts
  function compareText(a, b) {
    return a < b ? -1 : a > b ? 1 : 0;
  }

  // crates/nerve-extensions/js/extensions/atlassian/jira/markdown-adf.ts
  function markdownToAdf(markdown, media2) {
    const outer = activeMedia;
    activeMedia = media2;
    let content;
    try {
      content = parseBlocks(markdown.replaceAll("\r\n", "\n").split("\n"));
    } finally {
      activeMedia = outer;
    }
    return {
      type: "doc",
      version: 1,
      content: content.length > 0 ? content : [{ type: "paragraph" }]
    };
  }
  var activeMedia;
  function isLocalImageTarget(target2) {
    return !/^[a-z][a-z0-9+.-]*:|^\/\//i.test(target2);
  }
  function targetName(target2) {
    try {
      return decodeURIComponent(target2);
    } catch {
      return target2;
    }
  }
  var IMAGE = /!\[([^\]]*)\]\(([^)\s]+)\)/g;
  function mediaSingle(id, name) {
    return {
      type: "mediaSingle",
      attrs: { layout: "center" },
      content: [
        { type: "media", attrs: { type: "file", id, collection: "", alt: name } }
      ]
    };
  }
  function splitImages(line) {
    if (!activeMedia) return [line];
    const parts = [];
    let last = 0;
    for (const match of line.matchAll(IMAGE)) {
      if (!isLocalImageTarget(match[2])) continue;
      const name = targetName(match[2]);
      const id = activeMedia(name);
      if (!id) continue;
      parts.push(line.slice(last, match.index), mediaSingle(id, name));
      last = match.index + match[0].length;
    }
    parts.push(line.slice(last));
    return parts;
  }
  var FENCE = /^\s*(`{3,}|~{3,})\s*([\w+-]*)\s*$/;
  var HEADING = /^(#{1,6})\s+(.+?)\s*#*\s*$/;
  var RULE = /^\s*([-*_])(\s*\1){2,}\s*$/;
  var TASK_ITEM = /^\[([ xX])\]\s+(.*)$/;
  var localIdCounter = 0;
  var nextLocalId = () => `task-${++localIdCounter}`;
  var LIST_ITEM = /^(\s*)([-*+]|\d+[.)])\s+(.*)$/;
  var TABLE_SEPARATOR = /^\s*\|?\s*:?-+:?\s*(\|\s*:?-+:?\s*)*\|?\s*$/;
  var QUOTE = /^\s*>\s?(.*)$/;
  function parseBlocks(lines) {
    const out = [];
    let paragraph2 = [];
    const flush = () => {
      if (paragraph2.length === 0) return;
      out.push({ type: "paragraph", content: inlineLines(paragraph2) });
      paragraph2 = [];
    };
    for (let i = 0; i < lines.length; i += 1) {
      const line = lines[i];
      const fence = FENCE.exec(line);
      if (fence) {
        flush();
        const body = [];
        i += 1;
        const closing = new RegExp(
          `^\\s*${fence[1][0]}{${fence[1].length},}\\s*$`
        );
        while (i < lines.length && !closing.test(lines[i])) {
          body.push(lines[i]);
          i += 1;
        }
        out.push({
          type: "codeBlock",
          ...fence[2] ? { attrs: { language: fence[2] } } : {},
          ...body.length > 0 ? { content: [{ type: "text", text: body.join("\n") }] } : {}
        });
        continue;
      }
      if (!line.trim()) {
        flush();
        continue;
      }
      const heading = HEADING.exec(line);
      if (heading) {
        flush();
        out.push({
          type: "heading",
          attrs: { level: heading[1].length },
          content: inline2(heading[2])
        });
        continue;
      }
      if (RULE.test(line)) {
        flush();
        out.push({ type: "rule" });
        continue;
      }
      if (QUOTE.test(line)) {
        flush();
        const quoted = [];
        while (i < lines.length && QUOTE.test(lines[i])) {
          quoted.push(QUOTE.exec(lines[i])[1]);
          i += 1;
        }
        i -= 1;
        out.push({ type: "blockquote", content: parseBlocks(quoted) });
        continue;
      }
      if (line.includes("|") && i + 1 < lines.length && TABLE_SEPARATOR.test(lines[i + 1]) && lines[i + 1].includes("-")) {
        flush();
        const rows = [splitRow(line)];
        i += 2;
        while (i < lines.length && lines[i].trim() && lines[i].includes("|")) {
          rows.push(splitRow(lines[i]));
          i += 1;
        }
        i -= 1;
        out.push(table2(rows));
        continue;
      }
      if (LIST_ITEM.test(line)) {
        flush();
        const run = [];
        while (i < lines.length && lines[i].trim() && (LIST_ITEM.test(lines[i]) || /^\s+\S/.test(lines[i]))) {
          run.push(lines[i]);
          i += 1;
        }
        i -= 1;
        out.push(...parseList(run));
        continue;
      }
      for (const part of splitImages(line.trim())) {
        if (typeof part !== "string") {
          flush();
          out.push(part);
        } else if (part.trim()) paragraph2.push(part.trim());
      }
    }
    flush();
    return out;
  }
  function splitRow(line) {
    const text7 = line.trim().replace(/^\|/, "");
    const cells = [];
    let current = "";
    let last = 0;
    for (const match of text7.matchAll(/(\\*)\|/g)) {
      current += text7.slice(last, match.index);
      last = match.index + match[0].length;
      const slashes = match[1].length;
      if (slashes % 2 === 1) {
        current += `${"\\".repeat((slashes - 1) / 2)}|`;
      } else {
        cells.push(current + match[1]);
        current = "";
      }
    }
    current += text7.slice(last);
    if (current.trim() || last < text7.length || cells.length === 0) {
      cells.push(current);
    }
    return cells.map((cell) => cell.trim());
  }
  function table2(rows) {
    const width = Math.max(...rows.map((row) => row.length));
    const cell = (type, text7) => ({
      type,
      content: text7.split(/<br\s*\/?>/i).map((part) => part.trim()).map(
        (part) => part ? { type: "paragraph", content: inline2(part) } : { type: "paragraph" }
      )
    });
    return {
      type: "table",
      content: rows.map((row, index) => ({
        type: "tableRow",
        content: Array.from(
          { length: width },
          (_, column) => cell(index === 0 ? "tableHeader" : "tableCell", row[column] ?? "")
        )
      }))
    };
  }
  function parseList(lines) {
    const indents = lines.flatMap((line) => {
      const match = LIST_ITEM.exec(line);
      return match ? [match[1].length] : [];
    });
    const base = Math.min(...indents);
    const lists = [];
    let current;
    let nested = [];
    const after = [];
    const closeItem = () => {
      if (!current || nested.length === 0) return;
      const item = current.items[current.items.length - 1];
      const children2 = parseList(nested);
      if (current.task) {
        current.items.push(...children2.filter((c) => c.type === "taskList"));
        after.push(...children2.filter((c) => c.type !== "taskList"));
      } else item.content.push(...children2);
      nested = [];
    };
    const closeList = () => {
      closeItem();
      if (current) {
        lists.push({
          type: current.task ? "taskList" : current.ordered ? "orderedList" : "bulletList",
          ...current.task ? { attrs: { localId: nextLocalId() } } : {},
          content: current.items
        });
        lists.push(...after.splice(0));
      }
      current = void 0;
    };
    for (const line of lines) {
      const match = LIST_ITEM.exec(line);
      if (match && match[1].length <= base) {
        closeItem();
        const ordered = /\d/.test(match[2]);
        const checkbox = ordered ? null : TASK_ITEM.exec(match[3]);
        const task = checkbox !== null;
        if (current && (current.ordered !== ordered || current.task !== task))
          closeList();
        current ?? (current = { ordered, task, items: [] });
        current.items.push(
          checkbox ? {
            type: "taskItem",
            attrs: {
              localId: nextLocalId(),
              state: checkbox[1] === " " ? "TODO" : "DONE"
            },
            content: inline2(checkbox[2])
          } : {
            type: "listItem",
            content: [{ type: "paragraph", content: inline2(match[3]) }]
          }
        );
      } else {
        nested.push(line);
      }
    }
    closeList();
    return lists;
  }
  function inlineLines(lines) {
    return lines.flatMap((line, index) => [
      ...index > 0 ? [{ type: "hardBreak" }] : [],
      ...inline2(line)
    ]);
  }
  var INLINE = /\\([\\`*_[\]~<>#+\-.)!|])|(`+)(.+?)\2|!\[([^\]]*)\]\((\S+?)\)|\[((?:\\.|[^\]\\])+)\]\((\S+?)\)|\*\*(.+?)\*\*|__(.+?)__|~~(.+?)~~|\*(?!\s)(.+?)\*|\b_(?!\s)(.+?)_\b/;
  function codeText(text7) {
    return /^ .*\S.* $/s.test(text7) ? text7.slice(1, -1) : text7;
  }
  function inline2(text7, marks = []) {
    const out = [];
    const push = (value, extra = []) => {
      if (!value) return;
      const all = [...marks, ...extra];
      const previous = out.at(-1);
      if (previous && JSON.stringify(previous.marks) === JSON.stringify(all.length ? all : void 0)) {
        previous.text = `${String(previous.text)}${value}`;
        return;
      }
      out.push({
        type: "text",
        text: value,
        ...all.length > 0 ? { marks: all } : {}
      });
    };
    let rest = text7;
    for (let match = INLINE.exec(rest); match; match = INLINE.exec(rest)) {
      push(rest.slice(0, match.index));
      if (match[1] !== void 0) push(match[1]);
      else if (match[3] !== void 0)
        push(codeText(match[3]), [{ type: "code" }]);
      else if (match[5] !== void 0) {
        const target2 = match[5];
        const label = match[4] || target2;
        if (isLocalImageTarget(target2)) {
          activeMedia?.(targetName(target2));
          push(match[4] || targetName(target2));
        } else {
          out.push(
            ...inline2(label, [
              ...marks,
              { type: "link", attrs: { href: target2 } }
            ])
          );
        }
      } else if (match[6] !== void 0)
        out.push(
          ...inline2(match[6], [
            ...marks,
            { type: "link", attrs: { href: match[7] } }
          ])
        );
      else {
        const [body, mark] = match[8] !== void 0 ? [match[8], "strong"] : match[9] !== void 0 ? [match[9], "strong"] : match[10] !== void 0 ? [match[10], "strike"] : match[11] !== void 0 ? [match[11], "em"] : [match[12], "em"];
        out.push(...inline2(body, [...marks, { type: mark }]));
      }
      rest = rest.slice(match.index + match[0].length);
    }
    push(rest);
    return out;
  }

  // crates/nerve-extensions/js/extensions/atlassian/jira/media.ts
  var text3 = (value) => typeof value === "string" ? value : null;
  async function issueAttachments(session, key) {
    const issue = await jiraRequest(session.connection, {
      parse: jsonObject,
      path: `/issue/${pathSegment2(key)}`,
      query: { fields: "attachment" }
    });
    const raw = issue.fields?.attachment;
    return (Array.isArray(raw) ? raw : []).map((item) => {
      const attachment = item ?? {};
      const author = attachment.author ?? {};
      return {
        id: String(attachment.id ?? ""),
        filename: String(attachment.filename ?? ""),
        size: typeof attachment.size === "number" ? attachment.size : 0,
        mediaType: String(attachment.mimeType ?? ""),
        created: text3(attachment.created),
        author: text3(author.displayName)
      };
    }).sort((a, b) => compareText(a.created ?? "", b.created ?? ""));
  }
  async function mediaFileId(connection, attachment) {
    const path = `/attachment/content/${pathSegment2(attachment.id)}`;
    const response = await connection.ctx.http.request({
      url: `${connection.siteUrl}/rest/api/3${path}`,
      method: "HEAD",
      auth: { account: ACCOUNT_SETTING },
      response: "text"
    });
    const id = /\/file\/([0-9a-f-]{36})(?:\/|\?|$)/i.exec(response.url)?.[1];
    if (!id) {
      throw new Error(
        `Could not embed "${attachment.filename}": Jira gave no media id for attachment ${attachment.id} (HTTP ${response.status}).`
      );
    }
    return id;
  }
  function imageNames(markdown) {
    const names = /* @__PURE__ */ new Set();
    markdownToAdf(markdown, (name) => {
      names.add(name);
      return void 0;
    });
    return [...names].filter(isLocalImageTarget);
  }
  function hasLocalImages(markdown) {
    return imageNames(markdown).length > 0;
  }
  async function markdownDoc(session, key, markdown) {
    const names = imageNames(markdown);
    if (names.length === 0) return markdownToAdf(markdown);
    if (!key) {
      throw new Error(
        `Images (${names.join(", ")}) can only be embedded in an existing issue: create it with attachments: [...] or upload first, then update.`
      );
    }
    const attachments = await issueAttachments(session, key);
    const ids = /* @__PURE__ */ new Map();
    const connection = session.connection;
    await Promise.all(
      names.map(async (name) => {
        const match = attachments.filter((item) => item.filename === name).at(-1);
        if (!match) {
          throw new Error(
            `Image "${name}" is not an attachment of ${key}. Attached: ${listValues(attachments.map((item) => item.filename)) || "none"}. Upload it first with jira.attachments.upload, or pass attachments to issues.create.`
          );
        }
        if (!match.mediaType.startsWith("image/")) {
          throw new Error(
            `"${name}" is ${match.mediaType || "not an image"}; only images can be embedded. Link to other files by name instead.`
          );
        }
        ids.set(name, await mediaFileId(connection, match));
      })
    );
    return markdownToAdf(markdown, (name) => ids.get(name));
  }

  // crates/nerve-extensions/js/extensions/atlassian/jira/field-values.ts
  var MAX_LISTED = 40;
  var ACCOUNT_ID = /^(?:[0-9a-f]{24}|\d+:[0-9a-f-]{20,})$/i;
  var AUTOMATIC_FIELDS = /* @__PURE__ */ new Set([
    "project",
    "issuetype",
    "reporter",
    "summary",
    "comment"
  ]);
  function record(value) {
    return value && typeof value === "object" && !Array.isArray(value) ? value : {};
  }
  var text4 = (value) => typeof value === "string" ? value : null;
  function displayOf(value) {
    const item = record(value);
    return text4(item.value) ?? text4(item.name) ?? void 0;
  }
  function fieldMetaMap(fields) {
    const meta = /* @__PURE__ */ new Map();
    const entries = Array.isArray(fields) ? fields.map((raw) => [
      text4(record(raw).fieldId) ?? text4(record(raw).key) ?? "",
      raw
    ]) : Object.entries(record(fields));
    for (const [id, raw] of entries) {
      const field2 = record(raw);
      const schema = record(field2.schema);
      const options = Array.isArray(field2.allowedValues) ? field2.allowedValues.flatMap((item) => {
        const name = displayOf(item);
        return name === void 0 ? [] : [{ name, id: text4(record(item).id) }];
      }) : void 0;
      const allowed = options && [...new Set(options.map((o) => o.name))];
      meta.set(id, {
        id,
        name: text4(field2.name) ?? id,
        required: field2.required === true,
        hasDefault: field2.hasDefaultValue === true,
        type: text4(schema.type),
        items: text4(schema.items),
        kind: text4(schema.custom) ?? text4(schema.system),
        ...allowed && allowed.length > 0 ? { allowed, options } : {}
      });
    }
    return meta;
  }
  function listValues(values) {
    const shown = values.slice(0, MAX_LISTED).join(", ");
    return values.length > MAX_LISTED ? `${shown}, … (${values.length} in total)` : shown;
  }
  function missingFields(meta, payload) {
    return [...meta.values()].filter(
      (field2) => field2.required && !field2.hasDefault && !AUTOMATIC_FIELDS.has(field2.id) && !(field2.id in payload)
    );
  }
  function describeField(field2) {
    return field2.allowed ? `${field2.name} (values: ${listValues(optionLabels(field2))})` : field2.name;
  }
  function optionLabels(field2) {
    const options = field2.options ?? (field2.allowed ?? []).map((name) => ({ name, id: null }));
    const counts2 = /* @__PURE__ */ new Map();
    for (const { name } of options) counts2.set(name, (counts2.get(name) ?? 0) + 1);
    return options.map(
      ({ name, id }) => (counts2.get(name) ?? 0) > 1 && id ? `${name} (id ${id})` : name
    );
  }
  function canonical(field2, value) {
    if (!field2.allowed) return { name: value };
    const wanted = value.trim().toLowerCase();
    const options = field2.options ?? field2.allowed.map((name) => ({ name, id: null }));
    const byId = options.find(
      (item) => item.id !== null && item.id === value.trim()
    );
    if (byId) return { name: byId.name, id: byId.id ?? void 0 };
    const named2 = options.filter((item) => item.name.toLowerCase() === wanted);
    if (named2.length === 1) return { name: named2[0].name };
    if (named2.length > 1) {
      const ids = [...new Set(named2.flatMap((item) => item.id ?? []))];
      if (ids.length === 1) return { name: named2[0].name };
      throw new Error(
        `"${value}" matches several values for ${field2.name}: ${listValues(optionLabels(field2).filter((_, index) => options[index].name.toLowerCase() === wanted))}. Pass one id.`
      );
    }
    const close = closeMatches(value, field2.allowed, 3);
    throw new Error(
      `"${value}" is not a valid value for ${field2.name}.${close.length ? ` Did you mean: ${close.map((item) => `"${item}"`).join(", ")}?` : ""} Valid values: ${listValues(optionLabels(field2))}.`
    );
  }
  function strings(value, field2) {
    const items = Array.isArray(value) ? value : [value];
    if (items.some((item) => typeof item !== "string")) {
      throw new Error(`${field2} takes a string or an array of strings.`);
    }
    return items;
  }
  async function toApiFields(input, session, meta, scope) {
    const out = {};
    const catalog = /* @__PURE__ */ new Map();
    for (const [name, value] of Object.entries(input)) {
      const lowered = name.trim().toLowerCase();
      const known = [...meta.values()].find(
        (field3) => field3.id === name || field3.name.toLowerCase() === lowered
      );
      let id = known?.id;
      if (!id) {
        id = (await resolveFieldSelection([name], () => session.fields()))[0]?.id;
        if (!id) throw new Error(`Unknown Jira field "${name}".`);
        if (meta.size > 0 && !meta.has(id)) {
          throw new Error(
            `Field "${name}" is not available for this operation. Available: ${listValues([...meta.values()].map((field3) => field3.name))}.`
          );
        }
      }
      if (catalog.size === 0) {
        for (const info2 of await session.fields()) catalog.set(info2.id, info2);
      }
      const info = catalog.get(id);
      const field2 = meta.get(id) ?? {
        id,
        name: info?.name ?? name,
        required: false,
        hasDefault: false,
        type: info?.type ?? null,
        items: info?.items ?? null,
        kind: info?.kind ?? null
      };
      out[id] = await convert(field2, value, session, scope);
    }
    return out;
  }
  var named = (ref) => ref.id ? { id: ref.id } : { name: ref.name };
  var RICH_TEXT = /* @__PURE__ */ new Set(["description", "environment"]);
  async function convert(field2, value, session, scope) {
    if (value === null || value === void 0) return null;
    const { id, type, items } = field2;
    if (RICH_TEXT.has(id) || type === "string" && field2.kind?.endsWith(":textarea")) {
      return typeof value === "string" ? await markdownDoc(session, scope.issueKey, value) : value;
    }
    if (type === "user" || type === "array" && items === "user") {
      const resolve = async (item) => typeof item === "string" ? await userRef(item, field2.name, session, scope) : item;
      const users = type === "user" ? [await resolve(value)] : await Promise.all(strings(value, field2.name).map(resolve));
      return type === "user" ? users[0] : users;
    }
    if (typeof value !== "string" && !Array.isArray(value)) return value;
    if (id === "parent")
      return typeof value === "string" ? { key: value } : value;
    if (id === "labels") return strings(value, field2.name);
    if (id === "priority" || id === "resolution" || id === "issuetype" || type === "priority" || type === "resolution") {
      return typeof value === "string" ? named(canonical(field2, value)) : value;
    }
    if (items === "component" || items === "version" || id === "components" || id === "fixVersions" || id === "versions") {
      return strings(value, field2.name).map(
        (item) => named(canonical(field2, item))
      );
    }
    if (type === "option" || type === "array" && items === "option") {
      const options = strings(value, field2.name).map((item) => {
        const [parent, child, ...more] = item.split(" / ");
        if (child !== void 0 && more.length === 0) {
          return { value: parent.trim(), child: { value: child.trim() } };
        }
        const ref = canonical(field2, item);
        return ref.id ? { id: ref.id } : { value: ref.name };
      });
      return type === "option" ? options[0] : options;
    }
    return value;
  }
  async function userRef(query, field2, session, scope) {
    if (ACCOUNT_ID.test(query)) return { accountId: query };
    const { user, candidates } = await findAssignableUser(
      session.connection,
      query,
      { ...scope }
    );
    if (user) return { accountId: user.accountId };
    const where = scope.issueKey ?? scope.projectKey ?? "this site";
    if (candidates.length === 0) {
      throw new Error(
        `No assignable user matched "${query}" for ${field2} on ${where}. Use an exact email or name; jira.users.search lists users.`
      );
    }
    throw new Error(
      `Several users match "${query}" for ${field2}: ${candidates.slice(0, 5).map((user2) => `${user2.displayName} <${user2.emailAddress ?? "no email"}>`).join("; ")}. Use the email.`
    );
  }

  // crates/nerve-extensions/js/extensions/atlassian/jira/discovery.ts
  var PROJECT_INCLUDES = [
    "fields",
    "statuses",
    "releases",
    "boards",
    "sprints",
    "closedSprints",
    "epics"
  ];
  var LIMIT = 50;
  function record2(value) {
    return value && typeof value === "object" && !Array.isArray(value) ? value : {};
  }
  var list2 = (value) => Array.isArray(value) ? value : [];
  var text5 = (value) => typeof value === "string" ? value : null;
  async function projectIssueTypes(session, projectKey) {
    const page = await jiraRequest(session.connection, {
      parse: jsonObject,
      path: `/issue/createmeta/${pathSegment2(projectKey)}/issuetypes`,
      query: { maxResults: 100 }
    });
    return list2(page.issueTypes ?? page.values).map((raw) => {
      const type = record2(raw);
      return {
        id: String(type.id ?? ""),
        name: String(type.name ?? ""),
        subtask: type.subtask === true
      };
    });
  }
  async function createFieldMeta(session, projectKey, issueTypeId) {
    const page = await jiraRequest(session.connection, {
      parse: jsonObject,
      path: `/issue/createmeta/${pathSegment2(projectKey)}/issuetypes/${pathSegment2(issueTypeId)}`,
      query: { maxResults: 200 }
    }).catch(orWhenUnsupported(() => ({})));
    return fieldMetaMap(page.fields ?? page.values);
  }
  function pickIssueType(types, name, projectKey) {
    const found = types.find(
      (type) => type.name.toLowerCase() === name.trim().toLowerCase()
    );
    if (found) return found;
    const close = closeMatches(
      name,
      types.map((type) => type.name),
      3
    );
    throw new Error(
      `Unknown issue type "${name}" in project ${projectKey}.${close.length ? ` Did you mean: ${close.map((item) => `"${item}"`).join(", ")}?` : ""} Valid types: ${listValues(types.map((type) => type.name))}.`
    );
  }
  var typeName = (field2) => field2.items ? `${field2.type}<${field2.items}>` : field2.type ?? "unknown";
  async function createFields(session, key, issueType) {
    const all = await projectIssueTypes(session, key);
    const types = issueType ? [pickIssueType(all, issueType, key)] : all;
    return await Promise.all(
      types.map(async (type) => ({
        issueType: type.name,
        subtask: type.subtask,
        fields: [...(await createFieldMeta(session, key, type.id)).values()].filter((field2) => !AUTOMATIC_FIELDS.has(field2.id)).map((field2) => ({
          name: field2.name,
          required: field2.required && !field2.hasDefault,
          type: typeName(field2),
          ...field2.allowed ? { allowed: field2.allowed.slice(0, 40) } : {}
        }))
      }))
    );
  }
  async function statuses(session, key) {
    const raw = await jiraRequest(session.connection, {
      parse: jsonArray,
      path: `/project/${pathSegment2(key)}/statuses`
    });
    return raw.map((item) => {
      const type = record2(item);
      return {
        issueType: String(type.name ?? ""),
        statuses: list2(type.statuses).map((status) => {
          const info = record2(status);
          return `${String(info.name ?? "")} (${text5(record2(info.statusCategory).name) ?? "?"})`;
        })
      };
    });
  }
  async function releases(session, key) {
    const raw = await jiraRequest(session.connection, {
      parse: jsonArray,
      path: `/project/${pathSegment2(key)}/versions`
    });
    return raw.map((item) => {
      const version = record2(item);
      return {
        name: String(version.name ?? ""),
        released: version.released === true,
        archived: version.archived === true,
        releaseDate: text5(version.releaseDate),
        startDate: text5(version.startDate)
      };
    }).filter((version) => !version.archived).sort(
      (a, b) => Number(a.released) - Number(b.released) || compareText(b.releaseDate ?? "", a.releaseDate ?? "")
    ).slice(0, 100);
  }
  async function boards(session, key) {
    const page = await jiraRequest(session.connection, {
      api: "agile",
      parse: jsonObject,
      path: "/board",
      query: { projectKeyOrId: key, maxResults: LIMIT }
    });
    return list2(page.values).map((item) => {
      const board = record2(item);
      return {
        id: Number(board.id),
        name: String(board.name ?? ""),
        type: text5(board.type)
      };
    });
  }
  var CLOSED_SPRINTS = 10;
  var MAX_SPRINT_PAGES = 20;
  async function boardSprints(session, boardId, state, allPages) {
    const values = [];
    for (let page = 0; page < (allPages ? MAX_SPRINT_PAGES : 1); page += 1) {
      const response = await jiraRequest(session.connection, {
        api: "agile",
        parse: jsonObject,
        path: `/board/${boardId}/sprint`,
        query: { state, startAt: values.length, maxResults: LIMIT }
      }).catch(orWhenUnsupported(() => ({})));
      const batch = list2(response.values);
      values.push(...batch);
      if (batch.length === 0 || response.isLast !== false) break;
    }
    return values;
  }
  async function sprints(session, key, closed) {
    const perBoard = await Promise.all(
      (await boards(session, key)).map(async (board) => {
        const [open, done] = await Promise.all([
          boardSprints(session, board.id, "active,future", false),
          closed ? boardSprints(session, board.id, "closed", true) : Promise.resolve([])
        ]);
        return [...done.slice(-CLOSED_SPRINTS), ...open].map((item) => {
          const sprint = record2(item);
          return {
            id: Number(sprint.id),
            name: String(sprint.name ?? ""),
            state: text5(sprint.state),
            startDate: text5(sprint.startDate),
            endDate: text5(sprint.endDate),
            goal: text5(sprint.goal),
            boardId: board.id
          };
        });
      })
    );
    const seen = /* @__PURE__ */ new Set();
    return perBoard.flat().filter((sprint) => {
      if (seen.has(sprint.id)) return false;
      seen.add(sprint.id);
      return true;
    });
  }
  async function epics(session, key) {
    const page = await jiraRequest(session.connection, {
      parse: jsonObject,
      method: "POST",
      path: "/search/jql",
      body: {
        jql: `project = "${key.replaceAll('"', "")}" AND issuetype = Epic AND statusCategory != Done ORDER BY updated DESC`,
        fields: ["summary", "status"],
        maxResults: LIMIT
      }
    });
    return list2(page.issues).map((item) => {
      const issue = record2(item);
      const fields = record2(issue.fields);
      return {
        key: String(issue.key ?? ""),
        summary: text5(fields.summary),
        status: text5(record2(fields.status).name)
      };
    });
  }
  async function projectExtras(session, key, include, issueType) {
    const wanted = new Set(include);
    const extras = {};
    await Promise.all([
      wanted.has("fields") && createFields(session, key, issueType).then(
        (v) => extras.createFields = v
      ),
      wanted.has("statuses") && statuses(session, key).then((v) => extras.statuses = v),
      wanted.has("releases") && releases(session, key).then((v) => extras.releases = v),
      wanted.has("boards") && boards(session, key).then((v) => extras.boards = v),
      (wanted.has("sprints") || wanted.has("closedSprints")) && sprints(session, key, wanted.has("closedSprints")).then(
        (v) => extras.sprints = v
      ),
      wanted.has("epics") && epics(session, key).then((v) => extras.epics = v)
    ]);
    return extras;
  }

  // crates/nerve-extensions/js/extensions/atlassian/jira/report.ts
  function noteChange(session, kind, what) {
    session.ctx.report[kind](what);
  }

  // crates/nerve-extensions/js/extensions/atlassian/jira/extra-methods.ts
  var MAX_PROJECTS = 1e3;
  var PROJECT_PAGE_SIZE = 50;
  async function fetchJiraMe(session, connection) {
    const me = await jiraRequest(connection ?? session.connection, {
      parse: jsonObject,
      path: "/myself"
    });
    return {
      accountId: String(me.accountId ?? ""),
      name: String(me.displayName ?? ""),
      email: typeof me.emailAddress === "string" ? me.emailAddress : null,
      timeZone: typeof me.timeZone === "string" ? me.timeZone : null
    };
  }
  function rawBinaryNaming(path) {
    const extension = extname(String(path).split("?")[0] ?? "") || ".bin";
    return { base: "response", extension };
  }
  var jiraExtraMethods = [
    defineMethod({
      product: "jira",
      path: "attachments.download",
      risk: "external_read",
      bare: "id",
      options: ["id", "name"],
      signature: "/** Saves as `artifact:<filename>` (or `name`); max 100 MB. */ download(options: string | { id: string; name?: string }): Promise<FileHandle>",
      parse: (options) => ({
        id: nonEmptyString2(options.id, "id"),
        name: options.name === void 0 ? void 0 : artifactNameOf(options.name)
      }),
      authorize: ({ id }) => ({
        targets: [jiraAttachment(id)],
        summary: `attachment ${id}`
      }),
      resource: ({ id }) => `attachment ${id}`,
      async run({ id, name }, session) {
        const connection = session.connection;
        const meta = await jiraRequest(connection, {
          parse: jsonObject,
          path: `/attachment/${pathSegment2(id)}`
        });
        if (typeof meta.size === "number" && meta.size > MAX_STREAMED_FILE_BYTES) {
          throw attachmentTooLarge(id, meta.size);
        }
        const filename = artifactNameFor(
          String(meta.filename ?? `attachment-${id}`)
        );
        let target2 = name;
        if (!target2) {
          const extension = extname(filename);
          target2 = await session.ctx.artifacts.freshName(
            filename.slice(0, filename.length - extension.length),
            extension
          );
        }
        const { artifact } = await jiraDownloadToArtifact(connection, id, {
          name: target2
        });
        return artifact.handle;
      }
    }),
    defineMethod({
      product: "jira",
      path: "issues.delete",
      risk: "destructive",
      bare: "key",
      options: ["key", "subtasks"],
      signature: "/** `subtasks: true` also deletes subtasks (required if any). */ delete(options: string | { key: string; subtasks?: boolean }): Promise<{ key: string }>",
      parse: (options) => ({
        key: nonEmptyString2(options.key, "key"),
        subtasks: options.subtasks === true
      }),
      authorize: ({ key }) => ({
        targets: [jiraIssue(key)],
        summary: `DELETE issue ${key}`
      }),
      resource: ({ key }) => `issue ${key}`,
      async run({ key, subtasks }, session) {
        try {
          await jiraRequest(session.connection, {
            method: "DELETE",
            path: `/issue/${pathSegment2(key)}`,
            query: { deleteSubtasks: subtasks }
          });
        } catch (error) {
          if (!subtasks && hasStatus(error, 400)) {
            throw codedError(
              "BAD_REQUEST",
              `${key} was not deleted, probably because it has subtasks: pass { key: "${key}", subtasks: true } to delete them too. ${error.message}`
            );
          }
          throw error;
        }
        noteChange(session, "deleted", key);
        return { key };
      }
    }),
    defineMethod({
      product: "jira",
      path: "projects.list",
      risk: "external_read",
      options: [],
      signature: "list(): Promise<{ key: string; name: string; type: string }[]>",
      parse: () => void 0,
      authorize: () => ({
        targets: [],
        summary: "all projects"
      }),
      resource: () => "Jira projects",
      async run(_parsed, session) {
        const connection = session.connection;
        const projects = [];
        for (; ; ) {
          const page = await jiraRequest(connection, {
            parse: jsonObject,
            path: "/project/search",
            query: { startAt: projects.length, maxResults: PROJECT_PAGE_SIZE }
          });
          const batch = Array.isArray(page.values) ? page.values : [];
          for (const raw of batch) {
            const project = raw ?? {};
            projects.push({
              key: String(project.key ?? ""),
              name: String(project.name ?? ""),
              type: String(project.projectTypeKey ?? "")
            });
          }
          if (batch.length === 0 || page.isLast === true || projects.length >= MAX_PROJECTS) {
            return projects.slice(0, MAX_PROJECTS);
          }
        }
      }
    }),
    defineMethod({
      product: "jira",
      path: "users.me",
      risk: "external_read",
      options: [],
      signature: "me(): Promise<{ accountId: string; name: string; email: string | null; timeZone: string | null }>",
      parse: () => void 0,
      authorize: () => ({
        targets: [],
        summary: "current user"
      }),
      resource: () => "Jira user",
      run: (_parsed, session) => fetchJiraMe(session)
    }),
    definePositionalMethod({
      product: "jira",
      path: "adf.fromMarkdown",
      risk: "none",
      maxArgs: 1,
      signature: "fromMarkdown(markdown: string): Promise<object>",
      parse: ([markdown]) => nonEmptyString2(markdown, "markdown"),
      run: async (markdown) => markdownToAdf(markdown)
    }),
    definePositionalMethod({
      product: "jira",
      path: "adf.toMarkdown",
      risk: "none",
      maxArgs: 1,
      signature: "toMarkdown(doc: object): Promise<string>",
      parse: ([doc]) => {
        if (!doc || typeof doc !== "object" || Array.isArray(doc)) {
          throw new Error(
            "doc must be an ADF document object ({ type: 'doc', ... })."
          );
        }
        return doc;
      },
      run: async (doc) => adfToMarkdown(doc)
    })
  ];

  // crates/nerve-extensions/js/extensions/atlassian/shared/date.ts
  function parseDate(text7) {
    if (/^\s*\d{4}(-\d{2}(-\d{2})?)?($|[Tt ])/.test(text7))
      return new Date(text7.replace(/(\d)t(?=\d)/, "$1T").replace(/z$/, "Z"));
    if (/jan|feb|mar|apr|may|jun|jul|aug|sep|oct|nov|dec|\//i.test(text7))
      return new Date(text7);
    return new Date(Number.NaN);
  }

  // crates/nerve-extensions/js/extensions/atlassian/jira/edit-methods.ts
  var MAX_RANK_KEYS = 50;
  var list3 = (value) => Array.isArray(value) ? value : [];
  var record3 = (value) => value && typeof value === "object" && !Array.isArray(value) ? value : {};
  function startedOption(value) {
    if (value === void 0) return void 0;
    const started = parseDate(nonEmptyString2(value, "started"));
    if (Number.isNaN(started.getTime())) {
      throw new Error(
        "started must be an ISO date-time such as 2026-03-02T09:00:00Z."
      );
    }
    return started.toISOString().replace("Z", "+0000");
  }
  function commentOption(value) {
    if (value === void 0) return void 0;
    if (typeof value !== "string" || !value.trim()) {
      throw new Error("comment must be a non-empty Markdown string.");
    }
    return value;
  }
  var jiraEditMethods = [
    defineMethod({
      product: "jira",
      path: "issues.rank",
      risk: "external_write",
      options: ["keys", "before", "after"],
      signature: `/** Reorders up to ${MAX_RANK_KEYS} issues before or after another; pass exactly one of before/after. */ rank(options: { keys: string[]; before?: string; after?: string }): Promise<{ ranked: number }>`,
      parse: (options) => {
        const { keys } = options;
        if (!Array.isArray(keys) || keys.length === 0 || keys.length > MAX_RANK_KEYS || keys.some((key) => typeof key !== "string" || !key.trim())) {
          throw new Error(`keys must be 1 to ${MAX_RANK_KEYS} issue keys.`);
        }
        const before = optionalText(options.before)?.trim();
        const after = optionalText(options.after)?.trim();
        if (Boolean(before) === Boolean(after)) {
          throw new Error(
            'Pass exactly one of before or after, e.g. { keys: ["APP-3"], before: "APP-1" }.'
          );
        }
        return { keys, before, after };
      },
      authorize: ({ keys, before, after }) => ({
        targets: [...keys, before ?? after].map(jiraIssue),
        summary: `${keys.join(", ")} ${before ? `before ${before}` : `after ${after}`}`
      }),
      resource: ({ keys }) => `issue ${keys[0]}`,
      async run({ keys, before, after }, session) {
        await jiraRequest(session.connection, {
          api: "agile",
          method: "PUT",
          path: "/issue/rank",
          body: {
            issues: keys,
            ...before ? { rankBeforeIssue: before } : { rankAfterIssue: after }
          }
        });
        return { ranked: keys.length };
      }
    }),
    defineMethod({
      product: "jira",
      path: "issues.unlink",
      risk: "destructive",
      options: ["key", "to", "type"],
      signature: "/** Removes links between two issues (either direction); `type` only if linked several ways. */ unlink(options: { key: string; to: string; type?: string }): Promise<{ key: string; to: string; removed: number }>",
      parse: (options) => ({
        key: nonEmptyString2(options.key, "key"),
        to: nonEmptyString2(options.to, "to"),
        type: optionalText(options.type)?.trim()
      }),
      authorize: ({ key, to, type }) => ({
        targets: [jiraIssue(key), jiraIssue(to)],
        summary: `${key} ${type ?? "link"} ${to}`
      }),
      resource: ({ key }) => `issue ${key}`,
      async run({ key, to, type }, session) {
        const connection = session.connection;
        const issue = await jiraRequest(connection, {
          parse: jsonObject,
          path: `/issue/${pathSegment2(key)}`,
          query: { fields: "issuelinks" }
        });
        const links = list3(record3(issue.fields).issuelinks).map((raw) => {
          const link = record3(raw);
          const kind = record3(link.type);
          const outward = record3(link.outwardIssue).key !== void 0;
          const other = String(
            record3(outward ? link.outwardIssue : link.inwardIssue).key ?? ""
          );
          return {
            id: String(link.id ?? ""),
            other,
            name: String(kind.name ?? ""),
            phrase: String(outward ? kind.outward : kind.inward),
            phrases: [kind.name, kind.inward, kind.outward].map(
              (item) => String(item ?? "").toLowerCase()
            )
          };
        });
        const toKey = to.toUpperCase();
        const toThem = links.filter((link) => link.other.toUpperCase() === toKey);
        const wanted = type?.toLowerCase();
        const matches = wanted ? toThem.filter((link) => link.phrases.includes(wanted)) : toThem;
        if (matches.length === 0) {
          throw new Error(
            toThem.length === 0 ? `${key} has no link to ${to}. Its links: ${listValues(links.map((link) => `${link.phrase} ${link.other}`)) || "none"}.` : `${key} is linked to ${to} as ${listValues(toThem.map((link) => `"${link.name}"`))}, not "${type}".`
          );
        }
        const names = new Set(matches.map((link) => link.name));
        if (!wanted && names.size > 1) {
          throw new Error(
            `${key} is linked to ${to} in several ways (${listValues([...names])}); pass type.`
          );
        }
        for (const link of matches) {
          await jiraRequest(connection, {
            method: "DELETE",
            path: `/issueLink/${pathSegment2(link.id)}`
          });
        }
        noteChange(session, "deleted", `link ${key}→${to}`);
        return { key, to, removed: matches.length };
      }
    }),
    defineMethod({
      product: "jira",
      path: "worklogs.list",
      risk: "external_read",
      bare: "key",
      options: ["key"],
      signature: '/** All worklogs of an issue (the `worklog` field of issues.get stops at 20). */ list(options: string | { key: string }): Promise<NonNullable<Issue["worklog"]>>',
      parse: (options) => nonEmptyString2(options.key, "key"),
      authorize: (key) => ({ targets: [jiraIssue(key)], summary: key }),
      resource: (key) => `issue ${key}`,
      async run(key, session) {
        const connection = session.connection;
        const all = [];
        for (; ; ) {
          const page = await jiraRequest(connection, {
            parse: jsonObject,
            path: `/issue/${pathSegment2(key)}/worklog`,
            query: { startAt: all.length, maxResults: 1e3 }
          });
          const batch = list3(page.worklogs);
          all.push(...batch);
          const total = typeof page.total === "number" ? page.total : all.length;
          if (batch.length === 0 || all.length >= total) break;
        }
        return all.map(simplifyWorklog);
      }
    }),
    defineMethod({
      product: "jira",
      path: "worklogs.update",
      risk: "external_write",
      options: ["key", "id", "time", "started", "comment"],
      signature: "/** Ids from worklogs.list; only given parts change. */ update(options: { key: string; id: string; time?: string; started?: string; comment?: string }): Promise<WorklogRef>",
      parse: (options) => {
        const parsed = {
          key: nonEmptyString2(options.key, "key"),
          id: nonEmptyString2(options.id, "id"),
          time: optionalText(options.time)?.trim(),
          started: startedOption(options.started),
          comment: commentOption(options.comment)
        };
        if (!parsed.time && !parsed.started && !parsed.comment) {
          throw new Error("Pass at least one of time, started, comment.");
        }
        return parsed;
      },
      authorize: ({ key, id }) => ({
        targets: [jiraIssue(key)],
        summary: `${key} worklog ${id}`
      }),
      resource: ({ key }) => `issue ${key}`,
      async run({ key, id, time, started, comment }, session) {
        const worklog = await jiraRequest(session.connection, {
          parse: jsonObject,
          method: "PUT",
          path: `/issue/${pathSegment2(key)}/worklog/${pathSegment2(id)}`,
          body: {
            ...time ? { timeSpent: time } : {},
            ...started ? { started } : {},
            ...comment ? { comment: markdownToAdf(comment) } : {}
          }
        });
        noteChange(session, "updated", `worklog ${id} on ${key}`);
        return { id, timeSpent: String(worklog.timeSpent ?? time ?? "") };
      }
    }),
    defineMethod({
      product: "jira",
      path: "worklogs.delete",
      risk: "destructive",
      options: ["key", "id"],
      signature: "delete(options: { key: string; id: string }): Promise<{ id: string }>",
      parse: (options) => ({
        key: nonEmptyString2(options.key, "key"),
        id: nonEmptyString2(options.id, "id")
      }),
      authorize: ({ key, id }) => ({
        targets: [jiraIssue(key)],
        summary: `${key} worklog ${id}`
      }),
      resource: ({ key }) => `issue ${key}`,
      async run({ key, id }, session) {
        await jiraRequest(session.connection, {
          method: "DELETE",
          path: `/issue/${pathSegment2(key)}/worklog/${pathSegment2(id)}`
        });
        noteChange(session, "deleted", `worklog ${id} on ${key}`);
        return { id };
      }
    }),
    defineMethod({
      product: "jira",
      path: "attachments.list",
      risk: "external_read",
      bare: "key",
      options: ["key"],
      signature: "/** Oldest first; `![](filename)` embeds the newest duplicate. */ list(options: string | { key: string }): Promise<JiraAttachment[]>",
      parse: (options) => nonEmptyString2(options.key, "key"),
      authorize: (key) => ({ targets: [jiraIssue(key)], summary: key }),
      resource: (key) => `issue ${key}`,
      run: (key, session) => issueAttachments(session, key)
    }),
    defineMethod({
      product: "jira",
      path: "attachments.delete",
      risk: "destructive",
      bare: "id",
      options: ["id"],
      signature: "delete(options: string | { id: string }): Promise<{ id: string }>",
      parse: (options) => nonEmptyString2(options.id, "id"),
      authorize: (id) => ({
        targets: [jiraAttachment(id)],
        summary: `attachment ${id}`
      }),
      resource: (id) => `attachment ${id}`,
      async run(id, session) {
        await jiraRequest(session.connection, {
          method: "DELETE",
          path: `/attachment/${pathSegment2(id)}`
        });
        noteChange(session, "deleted", `attachment ${id}`);
        return { id };
      }
    })
  ];

  // crates/nerve-extensions/js/extensions/atlassian/jira/sprints.ts
  var import_extension_api12 = __toESM(require_extension_api(), 1);
  var PAGE = 50;
  var MAX_ISSUES = 1e3;
  var list4 = (value) => Array.isArray(value) ? value : [];
  var text6 = (value) => typeof value === "string" ? value : null;
  function sprintOf(raw) {
    return {
      id: Number(raw.id),
      name: String(raw.name ?? ""),
      state: text6(raw.state),
      startDate: text6(raw.startDate),
      endDate: text6(raw.endDate),
      goal: text6(raw.goal),
      boardId: Number(raw.originBoardId) || 0
    };
  }
  function sprintId(value, name = "id") {
    const id = Number(value);
    if (!Number.isInteger(id) || id <= 0) {
      throw new Error(
        `${name} must be a sprint id (number; jira.projects.get with include ["sprints"] lists them).`
      );
    }
    return id;
  }
  function dateOption(value, name) {
    if (value === void 0) return void 0;
    const date = parseDate(nonEmptyString2(value, name));
    if (Number.isNaN(date.getTime())) {
      throw new Error(
        `${name} must be an ISO date or date-time such as 2026-03-02 or 2026-03-02T09:00:00Z.`
      );
    }
    return date.toISOString();
  }
  function durationDays(value) {
    const text7 = nonEmptyString2(value, "duration").toLowerCase();
    const parts = [...text7.matchAll(/(\d+)\s*([wd])/g)];
    if (parts.length === 0 || parts.map((part) => part[0]).join("").replace(/\s/g, "") !== text7.replace(/\s/g, "")) {
      throw new Error('duration must look like "2w", "10d" or "1w 3d".');
    }
    return parts.reduce(
      (days, part) => days + Number(part[1]) * (part[2] === "w" ? 7 : 1),
      0
    );
  }
  async function getSprint(session, id) {
    return await jiraRequest(session.connection, {
      api: "agile",
      parse: jsonObject,
      path: `/sprint/${id}`
    });
  }
  async function putSprint(session, current, changes) {
    const body = {};
    for (const key of ["name", "goal", "state", "startDate", "endDate"]) {
      const value = changes[key] ?? current[key];
      if (value !== void 0 && value !== null) body[key] = value;
    }
    return sprintOf(
      await jiraRequest(session.connection, {
        api: "agile",
        parse: jsonObject,
        method: "PUT",
        path: `/sprint/${current.id}`,
        body
      })
    );
  }
  async function boardFor(session, board, project) {
    if (board !== void 0) return board;
    const key = project ?? session.connection.defaultProjectKey;
    if (!key) {
      throw new Error(
        'Pass board (id) or project (key): { project: "APP", name: "Sprint 5" }.'
      );
    }
    const page = await jiraRequest(session.connection, {
      api: "agile",
      parse: jsonObject,
      path: "/board",
      query: { projectKeyOrId: key, maxResults: PAGE }
    });
    const boards2 = list4(page.values).map((raw) => raw ?? {}).filter((item) => item.type !== "kanban").map((item) => ({ id: Number(item.id), name: String(item.name ?? "") }));
    if (boards2.length === 1) return boards2[0].id;
    throw new Error(
      boards2.length === 0 ? `Project ${key} has no scrum or team-managed board, which sprints need. Pass board (id) if one exists.` : `Project ${key} has several boards: ${boards2.map((item) => `${item.name} (${item.id})`).join(", ")}. Pass board.`
    );
  }
  async function sprintIssues(session, id, query) {
    return await collectPages({
      limit: query.limit,
      pageSize: PAGE,
      fetchPage: async ({ count, collected }) => {
        const page = await jiraRequest(session.connection, {
          api: "agile",
          parse: jsonObject,
          path: `/sprint/${id}/issue`,
          query: {
            jql: query.jql,
            fields: query.fields,
            startAt: collected,
            maxResults: count
          }
        });
        const items = list4(page.issues);
        const total = typeof page.total === "number" ? page.total : 0;
        return { items, more: collected + items.length < total };
      }
    });
  }
  async function moveIssues(session, keys, target2) {
    for (let i = 0; i < keys.length; i += PAGE) {
      await jiraRequest(session.connection, {
        api: "agile",
        method: "POST",
        path: target2 === "backlog" ? "/backlog/issue" : `/sprint/${target2}/issue`,
        body: { issues: keys.slice(i, i + PAGE) }
      });
    }
  }
  var sprintAuthorization = (id) => ({
    targets: [jiraSprint(id)],
    summary: `sprint ${id}`
  });
  var SPRINT = "Sprint";
  var jiraSprintMethods = [
    defineMethod({
      product: "jira",
      path: "sprints.create",
      risk: "external_write",
      options: ["board", "project", "name", "goal", "startDate", "endDate"],
      signature: `/** Creates a future sprint; \`board\` defaults to the project's only scrum board. */ create(options: { board?: number; project?: string; name: string; goal?: string; startDate?: string; endDate?: string }): Promise<${SPRINT}>`,
      parse: (options) => ({
        board: options.board === void 0 ? void 0 : sprintId(options.board, "board"),
        project: optionalText(options.project)?.trim(),
        name: nonEmptyString2(options.name, "name"),
        goal: optionalText(options.goal),
        startDate: dateOption(options.startDate, "startDate"),
        endDate: dateOption(options.endDate, "endDate")
      }),
      authorize: ({ board, project, name }) => ({
        targets: board !== void 0 ? [jiraBoard(board)] : project ? [jiraProject(project)] : [],
        summary: name
      }),
      resource: ({ project, board }) => board === void 0 ? `project ${project ?? "Jira"}` : `board ${board}`,
      async run({ board, project, name, goal, startDate, endDate }, session) {
        const originBoardId = await boardFor(session, board, project);
        const created = sprintOf(
          await jiraRequest(session.connection, {
            api: "agile",
            parse: jsonObject,
            method: "POST",
            path: "/sprint",
            body: {
              name,
              originBoardId,
              ...goal ? { goal } : {},
              ...startDate ? { startDate } : {},
              ...endDate ? { endDate } : {}
            }
          })
        );
        noteChange(session, "created", `sprint ${created.id}`);
        return { ...created, boardId: created.boardId || originBoardId };
      }
    }),
    defineMethod({
      product: "jira",
      path: "sprints.update",
      risk: "external_write",
      options: ["id", "name", "goal", "startDate", "endDate"],
      signature: `update(options: { id: number; name?: string; goal?: string; startDate?: string; endDate?: string }): Promise<${SPRINT}>`,
      parse: (options) => {
        const changes = {
          name: optionalText(options.name),
          goal: optionalText(options.goal),
          startDate: dateOption(options.startDate, "startDate"),
          endDate: dateOption(options.endDate, "endDate")
        };
        if (Object.values(changes).every((value) => value === void 0)) {
          throw new Error("Pass at least one of name, goal, startDate, endDate.");
        }
        return { id: sprintId(options.id), changes };
      },
      authorize: ({ id }) => sprintAuthorization(id),
      resource: ({ id }) => `sprint ${id}`,
      async run({ id, changes }, session) {
        const current = await getSprint(session, id);
        const updated = await putSprint(session, current, changes);
        noteChange(session, "updated", `sprint ${id}`);
        return updated;
      }
    }),
    defineMethod({
      product: "jira",
      path: "sprints.start",
      risk: "external_write",
      bare: "id",
      options: ["id", "endDate", "duration"],
      signature: `/** Starts a future sprint now. Needs \`endDate\` or \`duration\` ("2w", "10d") unless the sprint already has an end date. */ start(options: number | { id: number; endDate?: string; duration?: string }): Promise<${SPRINT}>`,
      parse: (options) => {
        if (options.endDate !== void 0 && options.duration !== void 0) {
          throw new Error("Pass endDate or duration, not both.");
        }
        return {
          id: sprintId(options.id),
          endDate: dateOption(options.endDate, "endDate"),
          days: options.duration === void 0 ? void 0 : durationDays(options.duration)
        };
      },
      authorize: ({ id }) => sprintAuthorization(id),
      resource: ({ id }) => `sprint ${id}`,
      async run({ id, endDate, days }, session) {
        const current = await getSprint(session, id);
        if (current.state !== "future") {
          throw new Error(
            `Sprint ${id} is ${String(current.state)}; only a future sprint can be started.`
          );
        }
        const now = /* @__PURE__ */ new Date();
        const end = endDate ?? (days === void 0 ? text6(current.endDate) : new Date(now.getTime() + days * 864e5).toISOString());
        if (!end) {
          throw new Error(
            `Sprint ${id} has no end date: pass endDate or duration (e.g. "2w").`
          );
        }
        const started = await putSprint(session, current, {
          state: "active",
          startDate: now.toISOString(),
          endDate: end
        });
        noteChange(session, "updated", `sprint ${id}`);
        return started;
      }
    }),
    defineMethod({
      product: "jira",
      path: "sprints.close",
      risk: "external_write",
      bare: "id",
      options: ["id", "moveOpenTo"],
      signature: `/** Closes an active sprint. Open (not Done) issues stay in the closed sprint unless \`moveOpenTo\` names a sprint id or "backlog". */ close(options: number | { id: number; moveOpenTo?: number | "backlog" }): Promise<${SPRINT} & { moved: string[] }>`,
      parse: (options) => {
        const target2 = options.moveOpenTo;
        const moveOpenTo = target2 === void 0 || target2 === "backlog" ? target2 : sprintId(target2, "moveOpenTo");
        return { id: sprintId(options.id), moveOpenTo };
      },
      // Moving the open issues is part of closing: the destination sprint is a second target.
      authorize: ({ id, moveOpenTo }) => ({
        targets: [
          jiraSprint(id),
          ...typeof moveOpenTo === "number" ? [jiraSprint(moveOpenTo)] : []
        ],
        summary: `sprint ${id}`
      }),
      resource: ({ id }) => `sprint ${id}`,
      async run({ id, moveOpenTo }, session) {
        const current = await getSprint(session, id);
        if (current.state !== "active") {
          throw new Error(
            `Sprint ${id} is ${String(current.state)}; only an active sprint can be closed.`
          );
        }
        if (moveOpenTo === id) {
          throw new Error('moveOpenTo must be a different sprint or "backlog".');
        }
        const openIssues = moveOpenTo === void 0 ? void 0 : await sprintIssues(session, id, {
          jql: "statusCategory != Done",
          fields: ["summary"],
          limit: MAX_ISSUES
        });
        if (openIssues?.more) {
          throw new Error(
            `Sprint ${id} has more than ${MAX_ISSUES} open issues; sprints.close moves at most ${MAX_ISSUES}. Nothing was changed. Move some with issues.move, then close again.`
          );
        }
        const open = (openIssues?.items ?? []).map(
          (raw) => String(raw.key ?? "")
        );
        const closed = await putSprint(session, current, { state: "closed" });
        if (moveOpenTo !== void 0 && open.length > 0) {
          await moveIssues(session, open, moveOpenTo);
        }
        noteChange(session, "updated", `sprint ${id}`);
        return { ...closed, moved: open };
      }
    }),
    defineMethod({
      product: "jira",
      path: "sprints.issues",
      risk: "external_read",
      bare: "id",
      options: ["id", "fields", "jql", "limit"],
      signature: "/** Like issues.search within the sprint; limit default 50, max 1000. */ issues(options: number | { id: number; fields?: string[]; jql?: string; limit?: number }): Promise<Issue[]>",
      parse: (options) => {
        const fields = options.fields;
        if (fields !== void 0 && (!Array.isArray(fields) || fields.some((item) => typeof item !== "string"))) {
          throw new Error("fields must be an array of field names or ids.");
        }
        return {
          id: sprintId(options.id),
          fields,
          jql: optionalText(options.jql),
          limit: clampInt(options.limit, PAGE, 1, MAX_ISSUES)
        };
      },
      authorize: ({ id }) => ({
        targets: [jiraSprint(id)],
        summary: `sprint ${id}`
      }),
      resource: ({ id }) => `sprint ${id}`,
      async run({ id, fields, jql, limit }, session, ctx) {
        const selection = fields ? await resolveFieldSelection(fields, () => session.fields()) : defaultSelection(DEFAULT_SEARCH_FIELDS);
        const { siteUrl } = session.connection;
        const { items: raw, more } = await sprintIssues(session, id, {
          jql,
          fields: selection.map((field2) => field2.id),
          limit
        });
        if (more) {
          ctx.report.note(
            limitNote(
              "jira.sprints.issues",
              limit,
              MAX_ISSUES,
              "issues",
              "the JQL"
            )
          );
        }
        return raw.map((issue) => flattenIssue(issue, siteUrl, selection));
      }
    }),
    defineMethod({
      product: "jira",
      path: "sprints.delete",
      risk: "destructive",
      bare: "id",
      options: ["id"],
      signature: "/** Future sprints only; other states throw (active: sprints.close). */ delete(options: number | { id: number }): Promise<{ id: number }>",
      parse: (options) => sprintId(options.id),
      authorize: (id) => sprintAuthorization(id),
      resource: (id) => `sprint ${id}`,
      async run(id, session) {
        const current = await getSprint(session, id);
        if (current.state !== "future") {
          throw new import_extension_api12.ExtensionError(
            "BAD_REQUEST",
            `Sprint ${id} is ${String(current.state)}; only a future sprint can be deleted.${current.state === "active" ? " Use sprints.close to end it." : ""}`
          );
        }
        await jiraRequest(session.connection, {
          api: "agile",
          method: "DELETE",
          path: `/sprint/${pathSegment2(String(id))}`
        });
        noteChange(session, "deleted", `sprint ${id}`);
        return { id };
      }
    })
  ];

  // crates/nerve-extensions/js/extensions/atlassian/jira/transitions.ts
  function matchTransition(transitions, query) {
    const normalized = normalize3(query);
    return transitions.find((transition) => {
      if (!transition || typeof transition !== "object") return false;
      const record5 = transition;
      const id = String(record5.id ?? "");
      const name = typeof record5.name === "string" ? record5.name : "";
      const to = nameOf(record5.to) ?? "";
      return id === query || normalize3(name) === normalized || normalize3(to) === normalized;
    });
  }
  function transitionSummary(transition) {
    if (!transition || typeof transition !== "object")
      return { value: transition };
    const record5 = transition;
    return { id: record5.id, name: record5.name, to: nameOf(record5.to) };
  }
  function normalize3(value) {
    return value.trim().toLowerCase();
  }

  // crates/nerve-extensions/js/extensions/atlassian/jira/write-methods.ts
  var MAX_MOVE_KEYS = 50;
  function fieldsOption(value, required) {
    if (value === void 0 && !required) return {};
    if (!value || typeof value !== "object" || Array.isArray(value)) {
      throw new Error(
        'fields must be an object of field names to values, e.g. { "Story Points": 3, Labels: ["a"] }.'
      );
    }
    if (required && Object.keys(value).length === 0) {
      throw new Error("fields must name at least one field to change.");
    }
    return value;
  }
  function markdownOption(value, name) {
    if (typeof value !== "string" || !value.trim()) {
      throw new Error(`${name} must be a non-empty Markdown string.`);
    }
    return value;
  }
  function record4(value) {
    return value && typeof value === "object" && !Array.isArray(value) ? value : {};
  }
  function attachmentSpecs2(value) {
    if (value === void 0) return [];
    if (!Array.isArray(value)) {
      throw new Error(
        "attachments must be an array of file handles or { file, filename? }."
      );
    }
    return value.map(parseAttachmentSpec);
  }
  async function loadFile(spec, session) {
    const info = await session.ctx.artifacts.info(spec.file);
    const filename = spec.filename ?? info.name;
    return {
      handle: spec.file,
      size: info.bytes,
      filename,
      mediaType: mediaTypeFor(filename)
    };
  }
  async function uploadFile(session, key, file) {
    const data = await jiraMultipartRequest(session.connection, {
      parse: anyJson,
      path: `/issue/${pathSegment2(key)}/attachments`,
      parts: [
        {
          name: "file",
          filename: file.filename,
          mediaType: file.mediaType,
          data: { handle: file.handle }
        }
      ]
    });
    const raw = record4(Array.isArray(data) ? data[0] : data);
    const id = String(raw.id ?? "");
    noteChange(session, "created", `attachment ${id} on ${key}`);
    return {
      id,
      filename: String(raw.filename ?? file.filename),
      mediaType: String(raw.mimeType ?? file.mediaType),
      size: typeof raw.size === "number" ? raw.size : file.size
    };
  }
  var jiraWriteMethods = [
    defineMethod({
      product: "jira",
      path: "issues.create",
      risk: "external_write",
      options: [
        "project",
        "type",
        "summary",
        "description",
        "fields",
        "attachments"
      ],
      signature: "/** Markdown description; `![](name.png)` embeds an `attachments` image. `fields`: names (jira.fields.list), plain values (users by email/name, options by name, Markdown for rich text). Missing or invalid values throw listing the valid ones. */ create(options: { project?: string; type: string; summary: string; description?: string; fields?: Fields; attachments?: AttachmentInput[] }): Promise<{ key: string; id: string; url: string; attachments?: { id: string; filename: string }[] }>",
      parse: (options) => ({
        project: optionalText(options.project)?.trim(),
        type: nonEmptyString2(options.type, "type"),
        summary: nonEmptyString2(options.summary, "summary"),
        description: options.description === void 0 ? void 0 : markdownOption(options.description, "description"),
        fields: fieldsOption(options.fields, false),
        attachments: attachmentSpecs2(options.attachments)
      }),
      authorize: ({ project, type, summary }) => ({
        targets: project ? [jiraProject(project)] : [],
        summary: `${project ?? "default project"} ${type}: ${summary}`
      }),
      // Attaching files is part of creating the issue; only the file reads need their own check.
      authorizeAlso: ({ attachments }) => attachmentReadAuthorizations(attachments),
      resource: ({ project }) => project ? `project ${project}` : "Jira",
      async run({ project, type, summary, description, fields, attachments }, session) {
        const connection = session.connection;
        const projectKey = project ?? connection.defaultProjectKey;
        if (!projectKey) {
          throw new Error(
            'project is required: pass { project: "APP" } (no default project is configured).'
          );
        }
        const files = [];
        for (const spec of attachments) files.push(await loadFile(spec, session));
        const deferred = Boolean(
          description && files.length > 0 && hasLocalImages(description)
        );
        const types = await projectIssueTypes(session, projectKey);
        const issueType = types.length > 0 ? pickIssueType(types, type, projectKey) : { id: "", name: type, subtask: false };
        const meta = issueType.id ? await createFieldMeta(session, projectKey, issueType.id) : /* @__PURE__ */ new Map();
        const payload = {
          ...await toApiFields(fields, session, meta, { projectKey }),
          project: { key: projectKey },
          issuetype: { name: issueType.name },
          summary,
          ...description && !deferred ? { description: await markdownDoc(session, void 0, description) } : {}
        };
        const missing = missingFields(meta, payload);
        if (missing.length > 0) {
          throw new Error(
            `${issueType.name} in ${projectKey} also requires: ${missing.map(describeField).join("; ")}. Pass them in fields by name.`
          );
        }
        const created = await jiraRequest(connection, {
          parse: jsonObject,
          method: "POST",
          path: "/issue",
          body: { fields: payload }
        });
        const key = String(created.key ?? "");
        noteChange(session, "created", key);
        const uploaded = [];
        try {
          for (const file of files) {
            const { id, filename } = await uploadFile(session, key, file);
            uploaded.push({ id, filename });
          }
          if (deferred && description) {
            await jiraRequest(connection, {
              method: "PUT",
              path: `/issue/${pathSegment2(key)}`,
              body: {
                fields: {
                  description: await markdownDoc(session, key, description)
                }
              }
            });
          }
        } catch (error) {
          throw new Error(
            `${key} was created, but ${error instanceof Error ? error.message : String(error)} Finish it with jira.attachments.upload / jira.issues.update; do not create it again.`,
            { cause: error }
          );
        }
        return {
          key,
          id: String(created.id ?? ""),
          url: `${connection.siteUrl}/browse/${key}`,
          ...uploaded.length > 0 ? { attachments: uploaded } : {}
        };
      }
    }),
    defineMethod({
      product: "jira",
      path: "issues.update",
      risk: "external_write",
      options: ["key", "fields"],
      signature: "/** Replaces the given fields; values as in create; null unassigns. */ update(options: { key: string; fields: Fields }): Promise<{ key: string; url: string; updated: string[] }>",
      parse: (options) => ({
        key: nonEmptyString2(options.key, "key"),
        fields: fieldsOption(options.fields, true)
      }),
      authorize: ({ key }) => ({
        targets: [jiraIssue(key)],
        summary: key
      }),
      resource: ({ key }) => `issue ${key}`,
      async run({ key, fields }, session) {
        const connection = session.connection;
        const editable = await jiraRequest(connection, {
          parse: jsonObject,
          path: `/issue/${pathSegment2(key)}/editmeta`
        }).catch(orWhenUnsupported(() => ({})));
        const payload = await toApiFields(
          fields,
          session,
          fieldMetaMap(editable.fields),
          { issueKey: key }
        );
        await jiraRequest(connection, {
          method: "PUT",
          path: `/issue/${pathSegment2(key)}`,
          body: { fields: payload }
        });
        noteChange(session, "updated", key);
        return {
          key,
          url: `${connection.siteUrl}/browse/${key}`,
          updated: Object.keys(fields)
        };
      }
    }),
    defineMethod({
      product: "jira",
      path: "issues.transition",
      risk: "external_write",
      options: ["key", "to", "fields", "comment"],
      signature: "/** Moves an issue to status `to` (e.g. Done). `to` is a status name. Required transition fields (e.g. Resolution) go in `fields`; errors list the valid choices. */ transition(options: { key: string; to: string; fields?: Fields; comment?: string }): Promise<{ key: string; status: string; url: string }>",
      parse: (options) => ({
        key: nonEmptyString2(options.key, "key"),
        to: nonEmptyString2(options.to, "to"),
        fields: fieldsOption(options.fields, false),
        comment: options.comment === void 0 ? void 0 : markdownOption(options.comment, "comment")
      }),
      authorize: ({ key, to }) => ({
        targets: [jiraIssue(key)],
        summary: `${key} → ${to}`
      }),
      resource: ({ key }) => `issue ${key}`,
      async run({ key, to, fields, comment }, session) {
        const connection = session.connection;
        const response = await jiraRequest(connection, {
          parse: jsonObject,
          path: `/issue/${pathSegment2(key)}/transitions`,
          query: { expand: "transitions.fields" }
        });
        const transitions = isArray(response.transitions) ? response.transitions : [];
        const transition = matchTransition(transitions, to);
        if (!transition) {
          const choices = [
            ...new Map(
              transitions.map(transitionSummary).map((item) => [`${String(item.to)}|${String(item.name)}`, item])
            ).values()
          ];
          throw new Error(
            `${key} cannot move to "${to}". Available: ${choices.length > 0 ? choices.map(
              (item) => `"${String(item.to)}" (via "${String(item.name)}")`
            ).join(", ") : "none (the issue may be in a final status)"}.`
          );
        }
        const { id, to: target2, fields: screen } = record4(transition);
        const status = String(record4(target2).name ?? to);
        const meta = fieldMetaMap(screen);
        const payload = await toApiFields(fields, session, meta, {
          issueKey: key
        });
        const missing = missingFields(meta, payload);
        if (missing.length > 0) {
          throw new Error(
            `Moving ${key} to "${status}" requires: ${missing.map(describeField).join("; ")}. Pass them in fields by name.`
          );
        }
        await jiraRequest(connection, {
          method: "POST",
          path: `/issue/${pathSegment2(key)}/transitions`,
          body: {
            transition: { id: String(id) },
            ...Object.keys(payload).length > 0 ? { fields: payload } : {}
          }
        });
        if (comment) {
          await jiraRequest(connection, {
            method: "POST",
            path: `/issue/${pathSegment2(key)}/comment`,
            body: { body: await markdownDoc(session, key, comment) }
          });
        }
        noteChange(session, "updated", key);
        return { key, status, url: `${connection.siteUrl}/browse/${key}` };
      }
    }),
    defineMethod({
      product: "jira",
      path: "comments.add",
      risk: "external_write",
      options: ["key", "body"],
      signature: "add(options: { key: string; body: string }): Promise<{ id: string; url: string }>",
      parse: (options) => ({
        key: nonEmptyString2(options.key, "key"),
        body: markdownOption(options.body, "body")
      }),
      authorize: ({ key }) => ({
        targets: [jiraIssue(key)],
        summary: key
      }),
      resource: ({ key }) => `issue ${key}`,
      async run({ key, body }, session) {
        const connection = session.connection;
        const comment = await jiraRequest(connection, {
          parse: jsonObject,
          method: "POST",
          path: `/issue/${pathSegment2(key)}/comment`,
          body: { body: await markdownDoc(session, key, body) }
        });
        const id = String(comment.id ?? "");
        noteChange(session, "created", `comment ${id} on ${key}`);
        return {
          id,
          url: `${connection.siteUrl}/browse/${key}?focusedCommentId=${id}`
        };
      }
    }),
    defineMethod({
      product: "jira",
      path: "comments.update",
      risk: "external_write",
      options: ["key", "id", "body"],
      signature: "update(options: { key: string; id: string; body: string }): Promise<{ id: string }>",
      parse: (options) => ({
        key: nonEmptyString2(options.key, "key"),
        id: nonEmptyString2(options.id, "id"),
        body: markdownOption(options.body, "body")
      }),
      authorize: ({ key, id }) => ({
        targets: [jiraIssue(key)],
        summary: `${key} comment ${id}`
      }),
      resource: ({ key }) => `issue ${key}`,
      async run({ key, id, body }, session) {
        await jiraRequest(session.connection, {
          method: "PUT",
          path: `/issue/${pathSegment2(key)}/comment/${pathSegment2(id)}`,
          body: { body: await markdownDoc(session, key, body) }
        });
        noteChange(session, "updated", `comment ${id} on ${key}`);
        return { id };
      }
    }),
    defineMethod({
      product: "jira",
      path: "comments.delete",
      risk: "destructive",
      options: ["key", "id"],
      signature: "delete(options: { key: string; id: string }): Promise<{ id: string }>",
      parse: (options) => ({
        key: nonEmptyString2(options.key, "key"),
        id: nonEmptyString2(options.id, "id")
      }),
      authorize: ({ key, id }) => ({
        targets: [jiraIssue(key)],
        summary: `${key} comment ${id}`
      }),
      resource: ({ key }) => `issue ${key}`,
      async run({ key, id }, session) {
        await jiraRequest(session.connection, {
          method: "DELETE",
          path: `/issue/${pathSegment2(key)}/comment/${pathSegment2(id)}`
        });
        noteChange(session, "deleted", `comment ${id} on ${key}`);
        return { id };
      }
    }),
    defineMethod({
      product: "jira",
      path: "issues.link",
      risk: "external_write",
      options: ["key", "to", "type"],
      signature: '/** `key` <type> `to`: type name or outward phrase ("Blocks", "blocks") makes key the subject; inward phrase ("is blocked by") the reverse. Unknown throws the valid ones. */ link(options: { key: string; to: string; type: string }): Promise<{ key: string; to: string; type: string }>',
      parse: (options) => ({
        key: nonEmptyString2(options.key, "key"),
        to: nonEmptyString2(options.to, "to"),
        type: nonEmptyString2(options.type, "type")
      }),
      authorize: ({ key, to, type }) => ({
        targets: [jiraIssue(key), jiraIssue(to)],
        summary: `${key} ${type} ${to}`
      }),
      resource: ({ key }) => `issue ${key}`,
      async run({ key, to, type }, session) {
        const connection = session.connection;
        const response = await jiraRequest(connection, {
          parse: jsonObject,
          path: "/issueLinkType"
        });
        const types = (isArray(response.issueLinkTypes) ? response.issueLinkTypes : []).map((raw) => {
          const item = record4(raw);
          return {
            name: String(item.name ?? ""),
            inward: String(item.inward ?? ""),
            outward: String(item.outward ?? "")
          };
        });
        const wanted = type.trim().toLowerCase();
        const byName = types.find((item) => item.name.toLowerCase() === wanted);
        const outward = types.find(
          (item) => item.outward.toLowerCase() === wanted
        );
        const inward = types.find((item) => item.inward.toLowerCase() === wanted);
        const match = byName ?? outward ?? inward;
        if (!match) {
          throw new Error(
            `Unknown link type "${type}". Valid types: ${listValues(
              types.map(
                (item) => `${item.name} ("${item.outward}" / "${item.inward}")`
              )
            )}.`
          );
        }
        const keyIsInward = byName !== void 0 || outward !== void 0;
        await jiraRequest(connection, {
          method: "POST",
          path: "/issueLink",
          body: {
            type: { name: match.name },
            inwardIssue: { key: keyIsInward ? key : to },
            outwardIssue: { key: keyIsInward ? to : key }
          }
        });
        noteChange(session, "created", `link ${key}→${to}`);
        return { key, to, type: match.name };
      }
    }),
    defineMethod({
      product: "jira",
      path: "worklogs.add",
      risk: "external_write",
      options: ["key", "time", "started", "comment"],
      signature: '/** `time` like "1h 30m"; `started` any ISO date-time (default now). */ add(options: { key: string; time: string; started?: string; comment?: string }): Promise<WorklogRef>',
      parse: (options) => ({
        key: nonEmptyString2(options.key, "key"),
        time: nonEmptyString2(options.time, "time"),
        started: startedOption(options.started),
        comment: options.comment === void 0 ? void 0 : markdownOption(options.comment, "comment")
      }),
      authorize: ({ key, time }) => ({
        targets: [jiraIssue(key)],
        summary: `${key} ${time}`
      }),
      resource: ({ key }) => `issue ${key}`,
      async run({ key, time, started, comment }, session) {
        const worklog = await jiraRequest(session.connection, {
          parse: jsonObject,
          method: "POST",
          path: `/issue/${pathSegment2(key)}/worklog`,
          body: {
            timeSpent: time,
            ...started ? { started } : {},
            ...comment ? { comment: markdownToAdf(comment) } : {}
          }
        });
        const id = String(worklog.id ?? "");
        noteChange(session, "created", `worklog ${id} on ${key}`);
        return {
          id,
          timeSpent: String(worklog.timeSpent ?? time)
        };
      }
    }),
    defineMethod({
      product: "jira",
      path: "attachments.upload",
      risk: "external_write",
      options: ["key", "file", "filename"],
      signature: "/** Attaches a file to an issue. Max 100 MB. A repeated filename adds a duplicate (unlike Confluence). */ upload(options: { key: string; file: FileHandle; filename?: string }): Promise<JiraAttachment>",
      parse: (options) => ({
        key: nonEmptyString2(options.key, "key"),
        spec: parseAttachmentSpec({
          file: options.file,
          filename: options.filename
        })
      }),
      authorize: ({ key, spec }) => ({
        targets: [jiraIssue(key)],
        summary: `${key} ← ${spec.filename ?? spec.file}`
      }),
      authorizeAlso: ({ spec }) => attachmentReadAuthorizations([spec]),
      resource: ({ key }) => `issue ${key}`,
      async run({ key, spec }, session) {
        return await uploadFile(session, key, await loadFile(spec, session));
      }
    }),
    defineMethod({
      product: "jira",
      path: "issues.move",
      risk: "external_write",
      options: ["keys", "sprint"],
      signature: '/** Max 50 issues into a sprint (id: projects.get include "sprints") or "backlog". */ move(options: { keys: string[]; sprint: number | "backlog" }): Promise<{ moved: string[] }>',
      parse: (options) => {
        const keys = options.keys;
        if (!Array.isArray(keys) || keys.length === 0 || keys.length > MAX_MOVE_KEYS || keys.some((key) => typeof key !== "string" || !key.trim())) {
          throw new Error(`keys must be 1 to ${MAX_MOVE_KEYS} issue keys.`);
        }
        const sprint = options.sprint;
        if (sprint !== "backlog" && !(Number.isInteger(sprint) && sprint > 0)) {
          throw new Error('sprint must be a sprint id (number) or "backlog".');
        }
        return { keys, sprint };
      },
      authorize: ({ keys, sprint }) => ({
        targets: [
          ...keys.map(jiraIssue),
          ...sprint === "backlog" ? [] : [jiraSprint(sprint)]
        ],
        summary: `${keys.join(", ")} → ${sprint === "backlog" ? "backlog" : `sprint ${sprint}`}`
      }),
      resource: ({ sprint }) => sprint === "backlog" ? "the backlog" : `sprint ${sprint}`,
      async run({ keys, sprint }, session) {
        await jiraRequest(session.connection, {
          api: "agile",
          method: "POST",
          path: sprint === "backlog" ? "/backlog/issue" : `/sprint/${sprint}/issue`,
          body: { issues: keys }
        });
        return { moved: keys };
      }
    })
  ];

  // crates/nerve-extensions/js/extensions/atlassian/jira/methods.ts
  var MAX_SEARCH_LIMIT = 1e3;
  var DEFAULT_SEARCH_LIMIT = 50;
  var SEARCH_PAGE_SIZE = 100;
  var MAX_COMMENTS = 1e3;
  var parseSearchPage = objectWithFields({ issues: isArray, nextPageToken: isString });
  function fieldsOption2(options) {
    const value = options.fields;
    if (value === void 0) return void 0;
    if (!Array.isArray(value) || value.some((item) => typeof item !== "string")) {
      throw new Error("fields must be an array of field names or ids.");
    }
    return value;
  }
  function selectFields(requested, defaults, session) {
    return requested ? resolveFieldSelection(requested, () => session.fields()) : Promise.resolve(defaultSelection(defaults));
  }
  async function rejectInvalidJql(connection, jql) {
    let errors;
    try {
      const response = await jiraRequest(connection, {
        parse: jsonObject,
        method: "POST",
        path: "/jql/parse",
        query: { validation: "strict" },
        body: { queries: [jql] }
      });
      const first = isArray(response.queries) ? response.queries[0] : void 0;
      const raw = first && typeof first === "object" ? first.errors : void 0;
      errors = isArray(raw) ? raw.filter(isString) : [];
    } catch {
      return;
    }
    if (errors.length > 0)
      throw new import_extension_api13.ExtensionError(
        "BAD_REQUEST",
        `Invalid JQL (Jira returned no issues): ${errors.join("; ")}`
      );
  }
  var readMethods = [
    defineMethod({
      product: "jira",
      path: "issues.search",
      risk: "external_read",
      bare: "jql",
      options: ["jql", "fields", "limit"],
      signature: "/** JQL needs a field restriction; a bare ORDER BY is rejected. `fields` replaces the default set. limit default 50, max 1000. */ search(options: string | { jql: string; fields?: string[]; limit?: number }): Promise<Issue[]>",
      parse: (options) => ({
        jql: nonEmptyString2(options.jql, "jql"),
        limit: clampInt(options.limit, DEFAULT_SEARCH_LIMIT, 1, MAX_SEARCH_LIMIT),
        fields: fieldsOption2(options)
      }),
      authorize: ({ jql }) => ({ targets: [], summary: jql }),
      resource: () => "this Jira search",
      async run({ jql, limit, fields }, session, ctx) {
        const selection = await selectFields(
          fields,
          DEFAULT_SEARCH_FIELDS,
          session
        );
        const connection = session.connection;
        let nextPageToken;
        const { items: issues, more } = await collectPages({
          limit,
          pageSize: SEARCH_PAGE_SIZE,
          fetchPage: async ({ count }) => {
            const page = await jiraRequest(connection, {
              parse: parseSearchPage,
              method: "POST",
              path: "/search/jql",
              body: {
                jql,
                fields: selection.map((field2) => field2.id),
                maxResults: count,
                ...nextPageToken ? { nextPageToken } : {}
              }
            });
            nextPageToken = page.nextPageToken;
            return {
              items: (page.issues ?? []).map(
                (raw) => flattenIssue(raw, connection.siteUrl, selection)
              ),
              more: Boolean(page.nextPageToken)
            };
          }
        });
        if (more) {
          ctx.report.note(
            limitNote(
              "jira.issues.search",
              limit,
              MAX_SEARCH_LIMIT,
              "issues",
              "the JQL"
            )
          );
        }
        if (issues.length === 0) await rejectInvalidJql(connection, jql);
        return issues;
      }
    }),
    defineMethod({
      product: "jira",
      path: "issues.get",
      risk: "external_read",
      bare: "key",
      options: ["key", "fields", "comments", "transitions"],
      signature: "/** `comments: true` adds all comments; `transitions: true` adds reachable statuses with requiredFields. */ get(options: string | { key: string; fields?: string[]; comments?: boolean; transitions?: boolean }): Promise<Issue & { comments?: IssueComment[]; transitions?: IssueTransition[] }>",
      parse: (options) => ({
        key: nonEmptyString2(options.key, "key"),
        fields: fieldsOption2(options),
        comments: options.comments === true,
        transitions: options.transitions === true
      }),
      authorize: ({ key }) => ({ targets: [jiraIssue(key)], summary: key }),
      resource: ({ key }) => `issue ${key}`,
      async run({ key, fields, comments, transitions }, session) {
        const selection = await selectFields(fields, DEFAULT_GET_FIELDS, session);
        const connection = session.connection;
        const raw = await jiraRequest(connection, {
          parse: jsonObject,
          path: `/issue/${pathSegment2(key)}`,
          query: { fields: selection.map((field2) => field2.id) }
        });
        const issue = flattenIssue(raw, connection.siteUrl, selection);
        if (comments) {
          delete issue.comment;
          issue.comments = await fetchComments(connection, key);
        }
        if (transitions) issue.transitions = await fetchTransitions(key, session);
        return issue;
      }
    }),
    defineMethod({
      product: "jira",
      path: "projects.get",
      risk: "external_read",
      bare: "key",
      options: ["key", "include", "issueType"],
      signature: '/** Lists a project\'s sprints, boards, epics, statuses, releases. `include` adds: "fields" (create fields per issue type with required/allowed; `issueType` limits), "statuses", "releases", "boards", "sprints" (active/future; "closedSprints" adds 10 latest per board), "epics" (open). */ get(options: string | { key: string; include?: ("fields" | "statuses" | "releases" | "boards" | "sprints" | "closedSprints" | "epics")[]; issueType?: string }): Promise<JiraProject>',
      parse: (options) => {
        const include = options.include ?? [];
        if (!Array.isArray(include) || include.some(
          (item) => !PROJECT_INCLUDES.includes(item)
        )) {
          throw new Error(
            `include must be an array of: ${PROJECT_INCLUDES.join(", ")}.`
          );
        }
        return {
          key: nonEmptyString2(options.key, "key"),
          include,
          issueType: optionalText(options.issueType)
        };
      },
      authorize: ({ key }) => ({ targets: [jiraProject(key)], summary: key }),
      resource: ({ key }) => `project ${key}`,
      async run({ key, include, issueType }, session) {
        const [project, extras] = await Promise.all([
          jiraRequest(session.connection, {
            parse: jsonObject,
            path: `/project/${pathSegment2(key)}`
          }),
          projectExtras(session, key, include, issueType)
        ]);
        return {
          key: project.key ?? key,
          name: project.name ?? null,
          lead: userOf(project.lead),
          issueTypes: namesOf(project.issueTypes),
          components: namesOf(project.components),
          versions: namesOf(project.versions),
          ...extras
        };
      }
    }),
    defineMethod({
      product: "jira",
      path: "users.search",
      risk: "external_read",
      bare: "query",
      options: ["query"],
      signature: "search(options: string | { query: string }): Promise<JiraUser[]>",
      parse: (options) => nonEmptyString2(options.query, "query"),
      authorize: (query) => ({ targets: [], summary: query }),
      resource: () => "Jira users",
      async run(query, session) {
        const response = await searchJiraUsers(session.connection, {
          query,
          maxResults: 50
        });
        return jiraUsersFromResponse(response).map((raw) => {
          const user = raw ?? {};
          return {
            accountId: user.accountId ?? null,
            name: user.displayName ?? null,
            email: user.emailAddress ?? null,
            active: user.active !== false
          };
        });
      }
    }),
    defineMethod({
      product: "jira",
      path: "fields.list",
      risk: "external_read",
      options: [],
      signature: "list(): Promise<JiraField[]>",
      parse: () => void 0,
      authorize: () => ({ targets: [], summary: "all fields" }),
      resource: () => "Jira fields",
      run: async (_parsed, session) => (await session.fields()).map(({ id, name, custom, type }) => ({
        id,
        name,
        custom,
        type
      }))
    }),
    definePositionalMethod({
      product: "jira",
      path: "request",
      risk: "destructive",
      riskFromArgs: true,
      maxArgs: 4,
      signature: '/** Path under /rest/api/3/ or /rest/agile/1.0/. Binary responses return a FileHandle; array query values repeat. */ request(method: "GET" | "POST" | "PUT" | "PATCH" | "DELETE", path: string, body?: unknown, query?: Record<string, string | number | boolean | (string | number)[]>): Promise<unknown>',
      parse: ([method2, path, body, query]) => ({
        method: rawMethod(method2),
        path,
        body,
        query
      }),
      // GET is an external read. Anything else cannot be analysed and counts as
      // destructive; a rule matching the method and path can still allow it.
      authorize: ({ method: method2, path }) => ({
        risk: method2 === "GET" ? "external_read" : "destructive",
        targets: [rawRequest("jira", `${method2} ${String(path)}`)],
        summary: `${method2} ${String(path)}`
      }),
      resource: ({ path }) => String(path),
      async run({ method: method2, path, body, query }, session) {
        return await jiraRawRequest(session.connection, {
          method: method2,
          path,
          body,
          query,
          binary: method2 === "GET" ? rawBinaryNaming(path) : void 0
        });
      }
    })
  ];
  var jiraMethods = [
    ...readMethods,
    ...jiraWriteMethods,
    ...jiraEditMethods,
    ...jiraSprintMethods,
    ...jiraExtraMethods
  ];
  async function fetchTransitions(key, session) {
    const response = await jiraRequest(session.connection, {
      parse: jsonObject,
      path: `/issue/${pathSegment2(key)}/transitions`,
      query: { expand: "transitions.fields" }
    });
    return (Array.isArray(response.transitions) ? response.transitions : []).map(
      (raw) => {
        const transition = raw ?? {};
        const target2 = transition.to ?? {};
        return {
          name: String(transition.name ?? ""),
          to: String(target2.name ?? ""),
          requiredFields: [...fieldMetaMap(transition.fields).values()].filter((field2) => field2.required && !field2.hasDefault).map((field2) => field2.name)
        };
      }
    );
  }
  async function fetchComments(connection, issueKey) {
    const comments = [];
    let startAt = 0;
    while (comments.length < MAX_COMMENTS) {
      const page = await jiraRequest(connection, {
        parse: jsonObject,
        path: `/issue/${pathSegment2(issueKey)}/comment`,
        query: { startAt, maxResults: 100, orderBy: "created" }
      });
      const batch = Array.isArray(page.comments) ? page.comments : [];
      comments.push(...batch.map(simplifyComment));
      startAt += batch.length;
      const total = typeof page.total === "number" ? page.total : startAt;
      if (batch.length === 0 || startAt >= total) break;
    }
    return comments;
  }
  function namesOf(value) {
    return Array.isArray(value) ? value.flatMap((item) => {
      const name = item?.name;
      return typeof name === "string" ? [name] : [];
    }) : [];
  }

  // crates/nerve-extensions/js/extensions/atlassian/storage/markdown-to-storage.ts
  function createMarkdownConverter() {
    function escapeXml(text7) {
      return text7.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;").replaceAll('"', "&quot;");
    }
    function cdata(text7) {
      return `<![CDATA[${text7.replaceAll("]]>", "]]]]><![CDATA[>")}]]>`;
    }
    function markdownToStorage2(markdown, state = { taskId: 1 }) {
      return blocks2(markdown.replaceAll("\r\n", "\n").split("\n"), state);
    }
    function isSafeUrl(url) {
      const compact = [...url].filter((char) => char > " ").join("");
      return /^(?:https?|mailto):/i.test(compact) || !/^[a-z][a-z0-9+.-]*:/i.test(compact);
    }
    const FENCE2 = /^ {0,3}(`{3,}|~{3,})\s*([^\s`]*)[^`]*$/;
    const HEADING2 = /^ {0,3}(#{1,6})\s+(.*?)\s*#*\s*$/;
    const RULE2 = /^ {0,3}([-*_])(?:\s*\1){2,}\s*$/;
    const LIST_ITEM2 = /^(\s*)([-*+]|\d+[.)])\s+(.*)$/;
    const TABLE_SEPARATOR2 = /^\s*\|?\s*:?-+:?\s*(\|\s*:?-+:?\s*)*\|?\s*$/;
    function blocks2(lines, state) {
      const out = [];
      let i = 0;
      while (i < lines.length) {
        const line = lines[i];
        if (line.trim() === "") {
          i++;
          continue;
        }
        const fence = FENCE2.exec(line);
        if (fence) {
          const marker = fence[1];
          const body = [];
          i++;
          while (i < lines.length && !new RegExp(`^ {0,3}${marker[0]}{${marker.length},}\\s*$`).test(
            lines[i]
          )) {
            body.push(lines[i]);
            i++;
          }
          i++;
          out.push(codeMacro(body.join("\n"), fence[2] || void 0));
          continue;
        }
        const heading = HEADING2.exec(line);
        if (heading) {
          const level = heading[1].length;
          out.push(`<h${level}>${inline3(heading[2])}</h${level}>`);
          i++;
          continue;
        }
        if (RULE2.test(line)) {
          out.push("<hr/>");
          i++;
          continue;
        }
        if (/^ {0,3}>/.test(line)) {
          const quoted = [];
          while (i < lines.length && /^ {0,3}>/.test(lines[i])) {
            quoted.push(lines[i].replace(/^ {0,3}> ?/, ""));
            i++;
          }
          out.push(`<blockquote>${blocks2(quoted, state)}</blockquote>`);
          continue;
        }
        if (line.includes("|") && i + 1 < lines.length && TABLE_SEPARATOR2.test(lines[i + 1]) && lines[i + 1].includes("-")) {
          const rows = [splitRow2(line)];
          i += 2;
          while (i < lines.length && lines[i].trim() !== "" && lines[i].includes("|")) {
            rows.push(splitRow2(lines[i]));
            i++;
          }
          out.push(tableXml(rows));
          continue;
        }
        if (LIST_ITEM2.test(line)) {
          const items = [];
          while (i < lines.length && (LIST_ITEM2.test(lines[i]) || lines[i].trim() === "" && i + 1 < lines.length && LIST_ITEM2.test(lines[i + 1]))) {
            if (lines[i].trim() !== "") items.push(lines[i]);
            i++;
          }
          out.push(listXml(items, state));
          continue;
        }
        const para = [];
        while (i < lines.length && lines[i].trim() !== "" && !startsBlock(lines, i)) {
          para.push(lines[i]);
          i++;
        }
        if (para.length === 0) {
          para.push(lines[i]);
          i++;
        }
        out.push(`<p>${paragraphInline(para)}</p>`);
      }
      return out.join("");
    }
    function startsBlock(lines, index) {
      const line = lines[index];
      if (index === 0) return false;
      return FENCE2.test(line) || HEADING2.test(line) || RULE2.test(line) || /^ {0,3}>/.test(line) || LIST_ITEM2.test(line) || line.includes("|") && index + 1 < lines.length && TABLE_SEPARATOR2.test(lines[index + 1]) && lines[index + 1].includes("-");
    }
    function paragraphInline(lines) {
      return lines.map((line, index) => {
        const hard = index < lines.length - 1 && /( {2,}|\\)$/.test(line);
        const text7 = hard ? line.replace(/( {2,}|\\)$/, "") : line;
        return inline3(text7.trim()) + (hard ? "<br/>" : "");
      }).join("\n");
    }
    function codeMacro(code, language, title) {
      return `<ac:structured-macro ac:name="code" ac:schema-version="1">` + (language ? `<ac:parameter ac:name="language">${escapeXml(language)}</ac:parameter>` : "") + (title ? `<ac:parameter ac:name="title">${escapeXml(title)}</ac:parameter>` : "") + `<ac:plain-text-body>${cdata(code)}</ac:plain-text-body></ac:structured-macro>`;
    }
    function splitRow2(line) {
      let text7 = line.trim();
      if (text7.startsWith("|")) text7 = text7.slice(1);
      if (text7.endsWith("|") && !text7.endsWith("\\|")) text7 = text7.slice(0, -1);
      const cells = [];
      let current = "";
      for (let i = 0; i < text7.length; i++) {
        const ch = text7[i];
        if (ch === "\\" && text7[i + 1] === "|") {
          current += "|";
          i++;
        } else if (ch === "`") {
          const end = text7.indexOf("`", i + 1);
          if (end > 0) {
            current += text7.slice(i, end + 1);
            i = end;
          } else current += ch;
        } else if (ch === "|") {
          cells.push(current.trim());
          current = "";
        } else current += ch;
      }
      cells.push(current.trim());
      return cells;
    }
    function tableXml(rows) {
      const width = Math.max(...rows.map((row) => row.length));
      const cell = (tag, row, column) => `<${tag}><p>${inline3(row[column] ?? "")}</p></${tag}>`;
      const render = (row, tag) => `<tr>${Array.from({ length: width }, (_, c) => cell(tag, row, c)).join("")}</tr>`;
      const [header, ...body] = rows;
      return `<table><tbody>${render(header, "th")}${body.map((row) => render(row, "td")).join("")}</tbody></table>`;
    }
    function listXml(lines, state) {
      const root = { indent: -1, ordered: false, text: "", children: [] };
      const stack = [root];
      for (const line of lines) {
        const match = LIST_ITEM2.exec(line);
        const indent = match[1].replaceAll("	", "    ").length;
        const item = {
          indent,
          ordered: /\d/.test(match[2]),
          text: match[3],
          children: []
        };
        while (stack.length > 1 && stack.at(-1).indent >= indent) stack.pop();
        stack.at(-1).children.push(item);
        stack.push(item);
      }
      return renderItems(root.children, state);
    }
    const TASK = /^\[( |x|X)\]\s+(.*)$/;
    function renderItems(items, state) {
      if (items.length === 0) return "";
      const groups = [];
      for (const item of items) {
        const last = groups.at(-1);
        if (last && last[0].ordered === item.ordered) last.push(item);
        else groups.push([item]);
      }
      return groups.map((group) => renderGroup(group, state)).join("");
    }
    function renderGroup(group, state) {
      const isTaskList = group.some((item) => TASK.test(item.text));
      if (isTaskList) {
        return `<ac:task-list>${group.map((item) => {
          const match = TASK.exec(item.text);
          const done = match ? match[1] !== " " : false;
          const text7 = match ? match[2] : item.text;
          const id = state.taskId++;
          return `<ac:task><ac:task-id>${id}</ac:task-id><ac:task-status>${done ? "complete" : "incomplete"}</ac:task-status><ac:task-body>${inline3(text7)}</ac:task-body></ac:task>` + // Nested tasks follow as a sibling task list.
          renderItems(item.children, state);
        }).join("")}</ac:task-list>`;
      }
      const tag = group[0].ordered ? "ol" : "ul";
      return `<${tag}>${group.map(
        (item) => `<li><p>${inline3(item.text)}</p>${renderItems(item.children, state)}</li>`
      ).join("")}</${tag}>`;
    }
    function inline3(text7) {
      let out = "";
      let i = 0;
      while (i < text7.length) {
        const ch = text7[i];
        if (ch === "\\" && i + 1 < text7.length && /[\\`*_{}[\]()#+\-.!|~<>]/.test(text7[i + 1])) {
          out += escapeXml(text7[i + 1]);
          i += 2;
          continue;
        }
        if (ch === "`") {
          const run = /^`+/.exec(text7.slice(i))[0];
          const end = text7.indexOf(run, i + run.length);
          if (end > 0) {
            out += `<code>${escapeXml(text7.slice(i + run.length, end).trim())}</code>`;
            i = end + run.length;
            continue;
          }
        }
        if (ch === "!" && text7[i + 1] === "[") {
          const link = parseLink(text7, i + 1);
          if (link && !isSafeUrl(link.url)) {
            out += escapeXml(link.label);
            i = link.end;
            continue;
          }
          if (link) {
            const alt = link.label ? ` ac:alt="${escapeXml(link.label)}"` : "";
            out += `<ac:image${alt}>${imageTarget(link.url)}</ac:image>`;
            i = link.end;
            continue;
          }
        }
        if (ch === "[") {
          const link = parseLink(text7, i);
          if (link && !isSafeUrl(link.url)) {
            out += inline3(link.label);
            i = link.end;
            continue;
          }
          if (link) {
            out += `<a href="${escapeXml(link.url)}">${inline3(link.label)}</a>`;
            i = link.end;
            continue;
          }
        }
        if (ch === "<") {
          const auto = /^<(https?:\/\/[^\s<>]+)>/.exec(text7.slice(i));
          if (auto) {
            out += `<a href="${escapeXml(auto[1])}">${escapeXml(auto[1])}</a>`;
            i += auto[0].length;
            continue;
          }
        }
        const emphasis = matchEmphasis(text7, i);
        if (emphasis) {
          out += `${emphasis.open}${inline3(emphasis.inner)}${emphasis.close}`;
          i = emphasis.end;
          continue;
        }
        out += escapeXml(ch);
        i++;
      }
      return out;
    }
    function imageTarget(url) {
      return `<ri:url ri:value="${escapeXml(url)}"/>`;
    }
    function parseLink(text7, start) {
      let depth = 0;
      let i = start;
      for (; i < text7.length; i++) {
        if (text7[i] === "\\") i++;
        else if (text7[i] === "[") depth++;
        else if (text7[i] === "]" && --depth === 0) break;
      }
      if (i >= text7.length || text7[i + 1] !== "(") return void 0;
      const label = text7.slice(start + 1, i);
      let j = i + 2;
      let parens = 1;
      for (; j < text7.length; j++) {
        if (text7[j] === "(") parens++;
        else if (text7[j] === ")" && --parens === 0) break;
      }
      if (j >= text7.length) return void 0;
      const target2 = text7.slice(i + 2, j).trim();
      const url = /^(\S+)(?:\s+".*")?$/.exec(target2)?.[1];
      if (!url) return void 0;
      return { label, url, end: j + 1 };
    }
    function matchEmphasis(text7, i) {
      const rest = text7.slice(i);
      const forms = [
        ["**", "<strong>", "</strong>"],
        ["__", "<strong>", "</strong>"],
        ["~~", '<span style="text-decoration: line-through;">', "</span>"],
        ["*", "<em>", "</em>"],
        ["_", "<em>", "</em>"]
      ];
      for (const [marker, open, close] of forms) {
        if (!rest.startsWith(marker)) continue;
        if (marker[0] === "_" && i > 0 && /\w/.test(text7[i - 1])) continue;
        const after = rest[marker.length];
        if (after === void 0 || /\s/.test(after)) continue;
        let from = marker.length;
        for (; ; ) {
          const end = rest.indexOf(marker, from);
          if (end < 0) break;
          const before = rest[end - 1];
          const next = rest[end + marker.length];
          const closes = before !== void 0 && !/\s/.test(before) && before !== "\\" && !(marker.length === 1 && next === marker) && !(marker[0] === "_" && next !== void 0 && /\w/.test(next));
          if (closes && end > marker.length) {
            return {
              open,
              close,
              inner: rest.slice(marker.length, end),
              end: i + end + marker.length
            };
          }
          from = end + marker.length;
        }
      }
      return void 0;
    }
    return { markdownToStorage: markdownToStorage2, isSafeUrl };
  }
  var { markdownToStorage } = createMarkdownConverter();
  var MARKDOWN_SANDBOX_SOURCE = `var __name = (target) => target;
var __converter = (${createMarkdownConverter.toString()})();
globalThis.__markdownToStorage = __converter.markdownToStorage;
globalThis.__isSafeUrl = __converter.isSafeUrl;`;

  // crates/nerve-extensions/js/extensions/atlassian/storage/storage-helpers.ts
  var STORAGE_BUILDERS = String.raw`globalThis.storage = (() => {
  const esc = (s) => String(s).replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");
  const unesc = (s) => s.replace(/&(amp|lt|gt|quot|#39);/g, (_, e) => ({ amp: "&", lt: "<", gt: ">", quot: '"', "#39": "'" })[e]);
  const cdata = (s) => "<![CDATA[" + String(s).split("]]>").join("]]]]><![CDATA[>") + "]]>";
  // Argument errors carry e.code like host failures.
  const bad = (message) => Object.assign(new Error(message), { code: "BAD_REQUEST" });
  const trusted = new Set();
  const T = (s) => { trusted.add(s); return s; };
  const raw = (xhtml) => T(String(xhtml));
  const ids = { taskId: 1 };
  const text = (v) => (v == null ? "" : String(v));
  const hex = (n) => Array.from({ length: n }, () => Math.floor(Math.random() * 16).toString(16)).join("");
  const uuid = () => hex(8) + "-" + hex(4) + "-4" + hex(3) + "-a" + hex(3) + "-" + hex(12);
  // A string that is storage XHTML but not trusted: markup in it would be escaped, so refuse instead.
  const looksLikeStorage = (s) => {
    const t = s.replace(/\x60\x60\x60[\s\S]*?\x60\x60\x60/g, "").replace(/\x60[^\x60\n]*\x60/g, "");
    return /<\/?(ac|ri):[a-z-]+/i.test(t) || /^\s*<(p|h[1-6]|ul|ol|table|div|blockquote)[\s>\/]/i.test(t);
  };
  const markdown = (md) => {
    if (looksLikeStorage(md)) {
      throw bad("This string is storage XHTML but not trusted markup (concatenating with + or editing a trusted string loses trust, and plain strings are Markdown). Pass an array [page.body, storage.p(...)] to append, use storage.replaceSection(page.body, heading, content), or wrap hand-written XHTML in storage.raw(xhtml). For literal HTML in Markdown, put it in backticks.");
    }
    return T(__markdownToStorage(md, ids));
  };
  // Inline content: trusted fragments as-is, anything else literal text (escaped); arrays are joined.
  const inline = (b) => Array.isArray(b) ? b.map(inline).join("") : trusted.has(b) ? b : esc(text(b));
  // Block content (RichText): trusted fragments as-is, plain strings are Markdown; arrays are joined.
  const INLINE_FRAGMENT = /^<(?:time|a|ac:link|ac:emoticon|strong|em|code|span)[\s>\/]|^<ac:structured-macro ac:name="status"|^<ac:structured-macro ac:name="jira"[^>]*>(?:<ac:parameter ac:name="key")/;
  // The text of a one-line Markdown part without its <p>, keeping the whitespace around it; undefined when it is a block.
  const inlineText = (s) => {
    if (!s.trim()) return s;
    if (s.includes("\n")) return undefined;
    const m = /^<p>((?:(?!<p>)[\s\S])*)<\/p>$/.exec(markdown(s));
    return m ? s.match(/^\s*/)[0] + m[1] + s.match(/\s*$/)[0] : undefined;
  };
  // Contiguous inline parts (text, dates, lozenges, links, mentions) around at least one fragment form ONE paragraph.
  const richParts = (parts) => {
    let out = "";
    let run = [];
    let hasFragment = false;
    const flush = () => {
      if (run.length) out += hasFragment && run.length > 1 ? "<p>" + run.map((r) => r.html).join("") + "</p>" : run.map((r) => rich(r.part)).join("");
      run = [];
      hasFragment = false;
    };
    for (const part of parts) {
      if (typeof part === "string" && trusted.has(part) && INLINE_FRAGMENT.test(part)) {
        run.push({ part, html: part });
        hasFragment = true;
        continue;
      }
      const t = typeof part === "string" && !trusted.has(part) ? inlineText(part) : undefined;
      if (t !== undefined) {
        run.push({ part, html: t });
        continue;
      }
      flush();
      out += rich(part);
    }
    flush();
    return out;
  };
  const rich = (b) => Array.isArray(b) ? richParts(b.flat(Infinity)) : trusted.has(b) ? b : markdown(text(b));
  const param = (name, value) => value == null || value === "" ? "" : '<ac:parameter ac:name="' + name + '">' + esc(value) + "</ac:parameter>";
  const macro = (name, params, body, attrs) =>
    T('<ac:structured-macro ac:name="' + name + '" ac:schema-version="1"' + (attrs || "") + ">" + params + (body || "") + "</ac:structured-macro>");
  const richBody = (b) => "<ac:rich-text-body>" + rich(b) + "</ac:rich-text-body>";
  const cellBody = (v) => Array.isArray(v) ? v.map(cellBody).join("") : trusted.has(v) ? v : "<p>" + esc(text(v)) + "</p>";
  const isCellObject = (v) => v !== null && typeof v === "object" && !Array.isArray(v);
  const span = (v) => (isCellObject(v) ? Math.max(1, Math.round(Number(v.colspan)) || 1) : 1);
  const cell = (tag, v) => {
    if (!isCellObject(v)) return "<" + tag + ">" + cellBody(v) + "</" + tag + ">";
    const rows = Math.round(Number(v.rowspan)) || 1;
    return "<" + tag + (span(v) > 1 ? ' colspan="' + span(v) + '"' : "") + (rows > 1 ? ' rowspan="' + rows + '"' : "") + ">" + cellBody(v.text) + "</" + tag + ">";
  };
  const width = (w) => {
    const n = Number(w);
    if (!Number.isFinite(n) || n <= 0) throw bad("column width must be a positive number of pixels");
    return Math.round(n);
  };
  const url = (u) => {
    const s = text(u);
    if (!__isSafeUrl(s)) throw bad("unsupported URL: only http(s), mailto, relative and anchor links are allowed");
    return s;
  };
  const LAYOUTS = { two_equal: 2, two_left_sidebar: 2, two_right_sidebar: 2, three_equal: 3, three_with_sidebars: 3 };
  const LAYOUT_NAMES = { default: 1, wide: 1, "full-width": 1 };
  const layoutAttr = (layout) => {
    const l = layout || "default";
    if (!LAYOUT_NAMES[l]) throw bad("layout must be one of: default, wide, full-width");
    return ' data-layout="' + l + '"';
  };
  // Confluence Cloud panel names -> storage macros (legacy colours: info blue, tip green, note yellow, warning red).
  const PANELS = { info: "info", success: "tip", tip: "tip", warning: "note", error: "warning", note: "panel" };
  const NOTE_PANEL = param("borderStyle", "solid") + param("borderColor", "#998DD9") + param("bgColor", "#EAE6FF");
  const COLOURS = { grey: "Grey", gray: "Grey", red: "Red", yellow: "Yellow", green: "Green", blue: "Blue", purple: "Purple" };
  const flag = (v) => (v ? "true" : "");
  // <ri:...> reference for links and macros: a page by title, an attachment by filename.
  const pageRef = (title, space) => '<ri:page ri:content-title="' + esc(title) + '"' + (space ? ' ri:space-key="' + esc(space) + '"' : "") + "/>";
  const linkBody = (label) => (label == null ? "" : "<ac:plain-text-link-body>" + cdata(label) + "</ac:plain-text-link-body>");
  const guardText = (v, what) => { if (typeof v !== "string" || !v.trim()) throw bad(what + " must be a non-empty string"); return v; };

  const table = (rows, opts) => {
    const o = opts || {};
    const list = Array.isArray(rows) ? rows : [];
    const given = (o.columns || []).map((c) => (typeof c === "string" ? { key: c } : { ...c, width: c.width == null ? 0 : width(c.width) }));
    const arrays = list.length > 0 && Array.isArray(list[0]);
    let header;
    let body;
    if (arrays) {
      header = given.length ? given.map((c) => c.title || c.key) : o.headerRow === false ? [] : list[0];
      body = given.length || o.headerRow === false ? list : list.slice(1);
    } else {
      const keys = given.length ? given.map((c) => c.key) : (list.length ? Object.keys(list[0]) : []);
      header = given.length ? given.map((c) => c.title || c.key) : keys;
      body = list.map((r) => keys.map((k) => r[k]));
    }
    const count = header.length || Math.max(0, ...body.map((r) => r.length));
    const layout = o.layout || "default";
    if (!LAYOUT_NAMES[layout]) throw bad("layout must be one of: default, wide, full-width");
    const total = { default: 760, wide: 960, "full-width": 1800 }[layout];
    let cols = "";
    if (given.some((c) => c.width)) {
      const known = given.reduce((n, c) => n + (c.width || 0), 0);
      const missing = given.filter((c) => !c.width).length;
      const rest = missing ? Math.max(56, Math.floor((total - known) / missing)) : 0;
      cols = "<colgroup>" + given.map((c) => '<col style="width: ' + (c.width || rest) + 'px;"/>').join("") + "</colgroup>";
    }
    const head = o.headerRow === false ? "" : "<tr>" + header.map((h) => cell("th", h)).join("") + "</tr>";
    const row = (r) => {
      const used = r.reduce((n, v) => n + span(v), 0);
      const cells = r.concat(Array(Math.max(0, count - used)).fill(""));
      return "<tr>" + cells.map((v, i) => cell(o.headerColumn && i === 0 ? "th" : "td", v)).join("") + "</tr>";
    };
    return T('<table data-layout="' + layout + '">' + cols + "<tbody>" + head + body.map(row).join("") + "</tbody></table>");
  };

  // ---- sections: replaceSection finds headings with their nesting depth ----
  const TAG = /<!\[CDATA\[[\s\S]*?\]\]>|<!--[\s\S]*?-->|<(\/?)([A-Za-z][\w:.-]*)((?:"[^"]*"|'[^']*'|[^'">])*)>/g;
  const headings = (xml) => {
    const found = [];
    const closes = [];
    const open = [];
    let depth = 0;
    for (const m of xml.matchAll(TAG)) {
      if (m[2] === undefined) continue;
      const level = /^h([1-6])$/.exec(m[2]);
      if (m[1]) {
        depth -= 1;
        const head = open.at(-1);
        if (level && head && head.level === Number(level[1]) && head.depth === depth) {
          head.end = m.index + m[0].length;
          head.text = unesc(xml.slice(head.tagEnd, m.index).replace(/<[^>]*>/g, "")).replace(/\s+/g, " ").trim();
          open.pop();
        }
        closes.push({ index: m.index, depth });
      } else if (!m[3].endsWith("/")) {
        if (level) {
          const head = { level: Number(level[1]), depth, start: m.index, tagEnd: m.index + m[0].length, end: -1, text: "" };
          found.push(head);
          open.push(head);
        }
        depth += 1;
      }
    }
    return { found: found.filter((h) => h.end > 0), closes };
  };
  const replaceSection = (body, heading, content) => {
    const xml = rich(body);
    const { found, closes } = headings(xml);
    const at = found.findIndex((h) => h.text === String(heading).trim());
    if (at < 0) {
      const names = found.slice(0, 40).map((h) => h.text).join(" | ");
      throw bad("no heading \"" + heading + "\" in the body. Headings: " + (names || "(none)"));
    }
    const h = found[at];
    let end = xml.length;
    const next = found.slice(at + 1).find((n) => n.depth === h.depth && n.level <= h.level);
    if (next) end = next.start;
    const close = closes.find((c) => c.index >= h.end && c.depth < h.depth);
    if (close && close.index < end) end = close.index;
    return T(xml.slice(0, h.end) + rich(content) + xml.slice(end));
  };

  // ---- RichText on the host-facing writes ----
  const withBody = (options) =>
    options !== null && typeof options === "object" && !Array.isArray(options) && options.body !== undefined
      ? { ...options, body: rich(options.body) }
      : options;
  const wrapHost = () => {
    const c = globalThis.confluence;
    if (!c || !c.pages || !c.comments) return;
    for (const [group, name] of [["pages", "create"], ["pages", "update"], ["comments", "add"], ["comments", "reply"], ["comments", "update"]]) {
      const original = c[group][name];
      c[group][name] = (options) => original(withBody(options));
    }
    const get = c.pages.get;
    c.pages.get = async (options) => {
      const page = await get(options);
      if (options && options.body === "storage" && page && typeof page.body === "string") T(page.body);
      return page;
    };
  };
  wrapHost();

  return {
    raw,
    escape: esc,
    replaceSection,
    heading: (level, v) => {
      const n = Number(level);
      if (!Number.isInteger(n) || n < 1 || n > 6) throw bad("heading level must be 1-6");
      return T("<h" + n + ">" + esc(text(v)) + "</h" + n + ">");
    },
    p: (body) => T("<p>" + inline(body == null ? "" : body) + "</p>"),
    link: (target, label) => {
      if (typeof target === "string") return T('<a href="' + esc(url(target)) + '">' + esc(label == null ? target : label) + "</a>");
      const t = target || {};
      const anchor = t.anchor ? ' ac:anchor="' + esc(t.anchor) + '"' : "";
      if (t.page) return T("<ac:link" + anchor + ">" + pageRef(guardText(t.page, "page"), t.space) + linkBody(label == null ? t.page : label) + "</ac:link>");
      if (t.attachment) return T("<ac:link><ri:attachment ri:filename=\"" + esc(t.attachment) + "\"/>" + linkBody(label == null ? t.attachment : label) + "</ac:link>");
      if (t.anchor) return T("<ac:link" + anchor + ">" + linkBody(label == null ? t.anchor : label) + "</ac:link>");
      throw bad("link target is a URL string, { page, space?, anchor? }, { attachment } or { anchor }");
    },
    anchor: (name) => macro("anchor", param("", guardText(name, "anchor name"))),
    date: (iso) => {
      if (!/^\d{4}-\d{2}-\d{2}$/.test(text(iso))) throw bad("date must be YYYY-MM-DD");
      return T('<time datetime="' + iso + '"/>');
    },
    mention: (accountId) => T('<ac:link><ri:user ri:account-id="' + esc(accountId) + '"/></ac:link>'),
    tasks: (items) =>
      T("<ac:task-list>" + items.map((item) => {
        const t = typeof item === "object" && item !== null && !Array.isArray(item) ? item : { text: item };
        return "<ac:task><ac:task-id>" + (ids.taskId++) + "</ac:task-id><ac:task-status>" + (t.done ? "complete" : "incomplete") +
          "</ac:task-status><ac:task-body>" + inline(t.text) + "</ac:task-body></ac:task>";
      }).join("") + "</ac:task-list>"),
    decisions: (items) => {
      const norm = items.map((item) => typeof item === "object" && item !== null && !Array.isArray(item) && !trusted.has(item) ? item : { text: item });
      const li = (v) => "<li>" + inline(v.text) + "</li>";
      return T('<ac:adf-extension><ac:adf-node type="decision-list"><ac:adf-attribute key="local-id">' + uuid() + "</ac:adf-attribute>" +
        norm.map((v) => '<ac:adf-node type="decision-item"><ac:adf-attribute key="local-id">' + uuid() +
          '</ac:adf-attribute><ac:adf-attribute key="state">' + (v.done === false ? "UNDECIDED" : "DECIDED") + '</ac:adf-attribute><ac:adf-content>' + inline(v.text) + "</ac:adf-content></ac:adf-node>").join("") +
        '</ac:adf-node><ac:adf-fallback><ul class="decision-list">' + norm.map(li).join("") + "</ul></ac:adf-fallback></ac:adf-extension>");
    },
    image: (source, opts) => {
      const o = opts || {};
      const external = /^https?:\/\//i.test(text(source));
      const ref = external ? '<ri:url ri:value="' + esc(url(source)) + '"/>' : '<ri:attachment ri:filename="' + esc(source) + '"/>';
      const img = '<ac:image ac:align="' + esc(o.align || "center") + '"' + (o.width ? ' ac:width="' + Math.round(o.width) + '"' : "") +
        (o.border ? ' ac:border="true"' : "") + (o.alt ? ' ac:alt="' + esc(o.alt) + '"' : "") + ">" + ref +
        (o.caption ? "<ac:caption><p>" + esc(o.caption) + "</p></ac:caption>" : "") + "</ac:image>";
      return T(o.link ? '<a href="' + esc(url(o.link)) + '">' + img + "</a>" : img);
    },
    viewFile: (filename, opts) =>
      macro("view-file", '<ac:parameter ac:name="name"><ri:attachment ri:filename="' + esc(filename) + '"/></ac:parameter>' + param("height", opts && opts.height)),
    layout: (cells, opts) => {
      const type = (opts && opts.type) || (cells.length === 3 ? "three_equal" : "two_equal");
      if (!LAYOUTS[type]) throw bad("layout type must be one of: " + Object.keys(LAYOUTS).join(", "));
      if (cells.length !== LAYOUTS[type]) throw bad("layout type " + type + " needs " + LAYOUTS[type] + " cells");
      return T('<ac:layout><ac:layout-section ac:type="' + type + '">' +
        cells.map((c) => "<ac:layout-cell>" + rich(c) + "</ac:layout-cell>").join("") + "</ac:layout-section></ac:layout>");
    },
    toc: (opts) => macro("toc", param("minLevel", opts && opts.minLevel) + param("maxLevel", opts && opts.maxLevel)),
    children: (opts) => macro("children", param("depth", opts && opts.depth) + param("all", flag(opts && opts.all))),
    attachments: () => macro("attachments", ""),
    excerpt: (body, opts) => macro("excerpt", param("hidden", flag(opts && opts.hidden)), richBody(body)),
    excerptInclude: (page, opts) =>
      macro("excerpt-include", '<ac:parameter ac:name=""><ac:link>' + pageRef(guardText(page, "page title"), opts && opts.space) + "</ac:link></ac:parameter>" + param("nopanel", flag(opts && opts.noPanel))),
    pageProperties: (props, opts) => {
      const rows = Object.entries(props || {}).map(([k, v]) => [k, v]);
      if (!rows.length) throw bad("pageProperties needs an object of label: value");
      return macro("details", param("hidden", flag(opts && opts.hidden)), "<ac:rich-text-body>" + table(rows, { headerRow: false, headerColumn: true }) + "</ac:rich-text-body>");
    },
    propertiesReport: (label, opts) => {
      const o = opts || {};
      const cql = 'label = "' + String(label).replace(/"/g, "") + '"' + (o.space ? ' and space = "' + String(o.space).replace(/"/g, "") + '"' : "");
      return macro("detailssummary", param("cql", cql) + param("headings", [].concat(o.headings || []).join(",")) + param("pageSize", o.limit));
    },
    panel: (type, body, opts) => {
      const name = PANELS[String(type)];
      if (!name) throw bad("panel type must be one of: info, note, success, warning, error");
      return macro(name, (String(type) === "note" ? NOTE_PANEL : "") + param("title", opts && opts.title), richBody(body));
    },
    expand: (title, body) => macro("expand", param("title", title), richBody(body)),
    status: (text, colour) =>
      macro("status", param("title", text) + param("colour", COLOURS[String(colour || "grey").toLowerCase()] || "Grey")),
    code: (code, opts) => {
      const o = opts || {};
      return macro("code", param("language", o.language) + param("title", o.title) + param("linenumbers", flag(o.lineNumbers)) + param("collapse", flag(o.collapse)),
        "<ac:plain-text-body>" + cdata(code) + "</ac:plain-text-body>");
    },
    jiraIssue: (key) => macro("jira", param("key", key)),
    jiraIssues: (jql, opts) => {
      const o = opts || {};
      const columns = Array.isArray(o.columns) ? o.columns : typeof o.columns === "string" ? o.columns.split(/[,;]/) : [];
      return macro("jira",
        param("jqlQuery", jql) + param("columns", columns.map((c) => String(c).trim()).filter(Boolean).join(";")) +
        param("maximumIssues", o.limit || o.maximumIssues) + param("serverId", o.serverId),
        "", layoutAttr(o.layout));
    },
    table,
  };
})();`;
  var STORAGE_PRELUDE = `${MARKDOWN_SANDBOX_SOURCE}
${STORAGE_BUILDERS}`;

  // crates/nerve-extensions/js/extensions/atlassian/declarations.ts
  var JIRA_DTS_TYPES = `type Str = string | null;
type Num = number | null;
type Fields = Record<string, unknown>;

interface WorklogRef {
  id: string;
  timeSpent: string;
}

/** created and author only in attachments.list. */
interface JiraAttachment {
  id: string;
  filename: string;
  mediaType: string;
  size: number;
  created?: Str;
  author?: Str;
}

interface JiraUser {
  name: Str;
  email: Str;
  accountId: Str;
}

interface Issue {
  key: string;
  id: string;
  url: string;
  summary: Str;
  status: Str;
  statusCategory: Str;
  type: Str;
  priority: Str;
  assignee: JiraUser | null;
  reporter: JiraUser | null;
  created: Str;
  updated: Str;
  resolution: Str;
  labels: string[];
  components: string[];
  fixVersions: string[];
  parent: { key: string; summary: Str } | null;
  /** Markdown. issues.get returns it; issues.search only if requested. */
  description?: Str;
  /** Present when named in \`fields\` (also attachment, subtasks: [key, summary, status] objects). */
  comment?: IssueComment[];
  /** direction "outward": this issue blocks/duplicates/… key; "inward": this issue is blocked by/duplicated by/… key. */
  issuelinks?: { id: Str; type: Str; direction: "outward" | "inward"; key: Str; summary: Str }[];
  worklog?: { id: Str; author: Str; started: Str; timeSpent: Str; timeSpentSeconds: Num; comment: Str }[];
  /** originalEstimate, remainingEstimate, timeSpent and their …Seconds. */
  timetracking?: Record<string, string | number | null>;
  /** Other requested fields by the name you passed (options as strings, users as names, rich text as Markdown). */
  [field: string]: unknown;
}

interface IssueComment {
  id: Str;
  author: Str;
  created: Str;
  /** Markdown. */
  body: string;
}

interface IssueTransition {
  name: string;
  to: string;
  requiredFields: string[];
}

interface Sprint {
  id: number;
  name: string;
  state: Str;
  startDate: Str;
  endDate: Str;
  goal: Str;
  boardId: number;
}

interface JiraProject {
  key: string;
  name: Str;
  lead: JiraUser | null;
  issueTypes: string[];
  components: string[];
  versions: string[];
  createFields?: {
    issueType: string;
    subtask: boolean;
    fields: { name: string; required: boolean; type: string; allowed?: string[] }[];
  }[];
  statuses?: { issueType: string; statuses: string[] }[];
  releases?: { name: string; released: boolean; releaseDate: Str; startDate: Str }[];
  boards?: { id: number; name: string; type: Str }[];
  sprints?: Sprint[];
  epics?: { key: string; summary: Str; status: Str }[];
}

interface JiraField {
  id: string;
  name: string;
  custom: boolean;
  type: Str;
}`;
  var CONFLUENCE_DTS_TYPES = `

interface Space {
  id: string;
  key: string;
  name: string;
  type: string | null;
  url: string;
}

interface PageSummary {
  id: string;
  title: string | null;
  /** Space key. */
  space: string | null;
  url: string;
  updated: string | null;
  parentId: string | null;
}

interface Page {
  id: string;
  title: string | null;
  /** Space key. */
  space: string | null;
  url: string;
  version: number | null;
  /** ISO timestamp of the current version. */
  updated: string | null;
  parentId: string | null;
  labels: string[];
  /** Markdown (read-only view), or storage XHTML with body: "storage" (trusted: splice into a RichText array). */
  body?: string;
  /** First 100 direct children; only with children: true. */
  children?: { id: string; title: string | null }[];
}

/** A new page whose body references its attachments (e.g. storage.image) ends at version 2. */
interface PageWrite {
  id: string;
  title: string | null;
  url: string;
  version: number | null;
  /** Applied automatically by the linter. */
  fixes: string[];
  /** Left for you to fix with pages.update. */
  warnings: string[];
  attachments?: AttachmentInfo[];
}

/** Markdown (HTML escaped) | storage.* output (trusted markup) | array of those, joined. A string of storage XHTML is rejected: use storage.raw or an array. */
type RichText = string | RichText[];

type AttachmentInput = FileHandle | { file: FileHandle; filename?: string; comment?: string };

interface ConfluenceComment {
  id: string;
  author: string | null;
  created: string | null;
  body: string;
  parentId: string | null;
  inline?: { selection: string; resolved: boolean };
}

interface AttachmentInfo {
  id: string;
  filename: string;
  mediaType: string;
  size: number;
  /** Bumped by a same-filename re-upload. */
  version?: number;
  comment?: string;
  /** Pixels of a PNG/JPEG; only in upload results, not attachments.list. */
  width?: number;
  height?: number;
}`;
  var ATLASSIAN_DTS_TYPES = `interface AtlassianPerson {
  accountId: string;
  name: string;
  email?: string;
}
interface AtlassianDefaults {
  jira?: { site: string; project?: string; user: AtlassianPerson };
  confluence?: { site: string; space?: string; user: AtlassianPerson };
}`;

  // crates/nerve-extensions/js/extensions/atlassian/manifest.ts
  var atlassianExtension = defineHostExtension({
    id: "atlassian",
    name: "Atlassian",
    description: "Jira and Confluence through one Atlassian account.",
    icon: "icon.svg",
    enabledByDefault: false,
    accounts: {
      atlassian: {
        label: "Atlassian account",
        fields: {
          name: { type: "string", label: "Name", maxLength: 128 },
          siteUrl: {
            type: "string",
            label: "Site URL",
            format: "url",
            placeholder: "https://acme.atlassian.net/"
          },
          email: { type: "string", label: "Email" },
          defaultProjectKey: { type: "string", label: "Default Jira project" },
          defaultSpaceKey: { type: "string", label: "Default Confluence space" }
        },
        secret: {
          label: "API token",
          help: "Create an API token in your Atlassian account settings."
        },
        auth: { scheme: "basic", user: "email" },
        origins: ["{siteUrl}"],
        test: testAtlassianAccount
      }
    },
    settings: {
      version: 1,
      fields: {
        account: {
          type: "account",
          kind: "atlassian",
          label: "Account",
          description: "The Atlassian account used for Jira and Confluence."
        },
        jira: {
          type: "boolean",
          label: "Jira",
          description: "Offer the jira namespace.",
          default: true
        },
        confluence: {
          type: "boolean",
          label: "Confluence",
          description: "Offer the confluence namespace.",
          default: true
        }
      }
    },
    permissions: {
      network: [
        "https://*.atlassian.net",
        "https://api.media.atlassian.com",
        "{account.siteUrl}"
      ]
    },
    namespaces: [
      (0, import_extension_api14.defineNamespace)({
        id: "atlassian",
        helper: true,
        session: (ctx) => AtlassianSession.create(ctx),
        enabledBy: ["jira", "confluence"],
        requires: { account: "account" },
        summary: "site, default project/space and current user",
        rules: [
          "Write to Jira and Confluence only on explicit user request; start with `await atlassian.defaults()`."
        ],
        methods: methodTable(atlassianMethods),
        types: ATLASSIAN_DTS_TYPES,
        docs: [
          {
            id: "atlassian/project-knowledge",
            whenToRead: "after exploring a Jira project or Confluence space, to save what you learned as a skill",
            file: "docs/project-knowledge.md"
          }
        ]
      }),
      (0, import_extension_api14.defineNamespace)({
        id: "jira",
        label: "Jira",
        session: (ctx) => JiraSession.create(ctx),
        enabledBy: "jira",
        requires: { account: "account" },
        summary: "issues, sprints, comments; bounded JQL",
        rules: [
          "Text is Markdown; methods take `key`; JQL needs a restriction (`project = X AND …`)."
        ],
        methods: methodTable(jiraMethods),
        types: JIRA_DTS_TYPES,
        docs: [
          {
            id: "jira/workflows",
            whenToRead: "before creating or updating issues",
            file: "docs/jira-workflows.md"
          },
          {
            id: "jira/raw",
            whenToRead: "when no method covers the task (`jira.request`)",
            file: "docs/jira-raw.md"
          }
        ]
      }),
      (0, import_extension_api14.defineNamespace)({
        id: "confluence",
        label: "Confluence",
        session: (ctx) => ConfluenceSession.create(ctx),
        enabledBy: "confluence",
        requires: { account: "account" },
        summary: "pages; bodies are Markdown or `storage.*` builders",
        rules: [
          'Methods take `id`. Edit with `body: "storage"` and the `version` you read (`CONFLICT` if newer).',
          "CQL search lags after a create; use `pages.get({ title })` for exact titles."
        ],
        methods: methodTable(confluenceMethods),
        types: CONFLUENCE_DTS_TYPES,
        docs: [
          {
            id: "confluence/writing",
            whenToRead: "before writing or editing a page",
            file: "docs/confluence-writing.md"
          },
          {
            id: "confluence/raw",
            whenToRead: "when no method covers the task (`confluence.request`, restrictions)",
            file: "docs/confluence-raw.md"
          }
        ]
      }),
      (0, import_extension_api14.defineNamespace)({
        id: "storage",
        enabledBy: "confluence",
        requires: { account: "account" },
        helper: true,
        summary: "builders for Confluence storage-format bodies",
        methods: {},
        types: "",
        docs: [
          {
            id: "storage/builders",
            whenToRead: "before building page bodies with panels, tables, macros or images",
            file: "docs/storage.md"
          }
        ]
      })
    ],
    prelude: STORAGE_PRELUDE
  });

  // crates/nerve-extensions/js/extensions/atlassian/bundle.ts
  globalThis.__nerveExtension = atlassianExtension;
})();
