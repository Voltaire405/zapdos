// Zapdos Notes, HU-01 (2, 3, 8). Solo se carga al exportar.
import type { Element, Root } from "hast";
import rehypeRaw from "rehype-raw";
import rehypeSanitize, { defaultSchema } from "rehype-sanitize";
import rehypeStringify from "rehype-stringify";
import remarkGfm from "remark-gfm";
import remarkParse from "remark-parse";
import remarkRehype from "remark-rehype";
import { unified } from "unified";
import { visit } from "unist-util-visit";

// Antes de sanear, para poder rescatar la dirección de una imagen externa sin texto.
function prepareImages() {
  return (tree: Root) => {
    visit(tree, "element", (node, index, parent) => {
      if (node.tagName !== "img" || !parent || index === undefined) return;
      const src = String(node.properties.src ?? "");
      if (/^data:image\/(png|jpeg|gif|webp|avif);base64,[a-z0-9+/]+=*$/i.test(src)) return;
      const alt = String(node.properties.alt ?? "").trim();
      const address = /^data:/i.test(src) ? "" : src;
      parent.children[index] = { type: "text", value: alt || address || "Imagen" };
    });
  };
}

// Mantener juntas las celdas y su encabezado cuando hay demasiadas columnas para A4.
function splitWideTables() {
  const columns = 10;
  return (tree: Root) => {
    visit(tree, "element", (table, index, parent) => {
      if (table.tagName !== "table" || !parent || index === undefined) return;
      const sections = table.children.filter((node): node is Element => node.type === "element");
      const rows = sections.map(section => section.children
        .filter((node): node is Element => node.type === "element" && node.tagName === "tr")
        .map(row => ({ ...row, children: row.children.filter(cell => cell.type === "element") })));
      const width = rows.flat().reduce((n, row) => Math.max(n, row.children.length), 0);
      if (width <= columns) return;
      const parts: Element[] = [];
      for (let start = 0; start < width; start += columns) {
        const children = sections.map((section, i) => ({
          ...section,
          children: rows[i].map(row => ({ ...row, children: row.children.slice(start, start + columns) })),
        }));
        parts.push({ ...table, children });
      }
      parent.children.splice(index, 1, ...parts);
      return index + parts.length;
    });
  };
}

const renderer = unified()
  .use(remarkParse)
  .use(remarkGfm)
  .use(remarkRehype, { allowDangerousHtml: true, footnoteLabel: "Notas al pie", footnoteBackLabel: "Volver al texto" })
  .use(rehypeRaw)
  .use(prepareImages)
  .use(rehypeSanitize, {
    ...defaultSchema,
    tagNames: defaultSchema.tagNames?.filter(tag => tag !== "source" && tag !== "picture"),
    strip: ["script", "style", "iframe", "object", "template"],
    attributes: {
      ...defaultSchema.attributes,
      "*": ["id", "lang", "dir", "title", "align", "start", "checked", "open"],
      img: ["alt", "src"],
    },
    protocols: { ...defaultSchema.protocols, src: ["data"], href: ["http", "https", "mailto"] },
    clobberPrefix: "",
  })
  .use(splitWideTables)
  .use(rehypeStringify);

/** Una definición de enlace por sí sola no deja contenido imprimible. */
export function noteHtml(text: string): string {
  const tree = renderer.runSync(renderer.parse(text));
  let visible = false;
  visit(tree, node => {
    if (node.type === "text" && node.value.trim()) visible = true;
    if (node.type === "element" && ["img", "hr", "input"].includes(node.tagName)) visible = true;
  });
  return visible ? renderer.stringify(tree) : "";
}
