globalThis.pptxText = async (bytes) => {
  const zip = await JSZip.loadAsync(bytes);
  const decode = (s) => s.replace(/&lt;/g, "<").replace(/&gt;/g, ">").replace(/&quot;/g, '"').replace(/&apos;/g, "'")
    .replace(/&#(\d+);/g, (_, n) => String.fromCodePoint(+n))
    .replace(/&#x([0-9a-f]+);/gi, (_, n) => String.fromCodePoint(parseInt(n, 16)))
    .replace(/&amp;/g, "&");
  const paragraphs = (xml) => [...xml.matchAll(/<a:p[ >][\s\S]*?<\/a:p>/g)]
    .map((p) => [...p[0].matchAll(/<a:t[^>]*>([\s\S]*?)<\/a:t>|<a:br\s*\/>/g)].map((m) => m[1] === undefined ? "\n" : decode(m[1])).join(""))
    .filter(Boolean);
  const number = (name) => +name.match(/(\d+)\.xml$/)[1];
  const names = Object.keys(zip.files).filter((n) => /^ppt\/slides\/slide\d+\.xml$/.test(n)).sort((a, b) => number(a) - number(b));
  const slides = [];
  for (const name of names) {
    const text = paragraphs(await zip.file(name).async("string")).join("\n");
    const notesFile = zip.file(name.replace("slides/slide", "notesSlides/notesSlide"));
    const notes = notesFile ? paragraphs(await notesFile.async("string")).filter((line) => !/^\d+$/.test(line)).join("\n") : "";
    slides.push({ index: slides.length + 1, text, notes });
  }
  return { slides };
};