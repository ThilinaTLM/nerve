(() => {
  const mammoth = globalThis.mammoth;
  const input = (value) => {
    if (value instanceof ArrayBuffer) return { arrayBuffer: value };
    if (ArrayBuffer.isView(value)) {
      const { buffer, byteOffset, byteLength } = value;
      return { arrayBuffer: buffer.slice(byteOffset, byteOffset + byteLength) };
    }
    return value;
  };
  const placeholder = (text) => text
    .replace(/<img[^>]*src="qsimg:([^"]*)"[^>]*>/g, "[image: $1]")
    .replace(/!\[[^\]]*\]\(qsimg:([^)]*)\)/g, "[image: $1]");
  for (const name of ["convertToHtml", "convertToMarkdown"]) {
    const original = mammoth[name];
    mammoth[name] = async (source, options) => {
      const own = options && options.convertImage;
      const result = await original.call(mammoth, input(source), own ? options : {
        ...options,
        convertImage: mammoth.images.imgElement(async (image) => ({ src: "qsimg:" + image.contentType })),
      });
      if (!own) result.value = placeholder(result.value);
      return result;
    };
  }
  const extract = mammoth.extractRawText;
  mammoth.extractRawText = (source, options) => extract.call(mammoth, input(source), options);
})();