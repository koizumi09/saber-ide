import typeSystem from "../../schema/type-system.json";
import { parsePinType } from "./languages";

export type VariableTypePickerMode = "canonical" | "rust";

export interface TypeNode {
  name: string;
  args: TypeNode[];
}

export interface TypeOption {
  value: string;
  label: string;
  description: string;
  keywords: string[];
}

function typeOption(item: {
  name: string;
  label: string;
  description: string;
  keywords: string[];
}): TypeOption {
  return {
    value: item.name,
    label: item.label,
    description: item.description,
    keywords: item.keywords,
  };
}

const CANONICAL_OPTIONS: TypeOption[] = [
  ...typeSystem.canonical.primitives.map(typeOption),
  ...typeSystem.canonical.containers
    .filter((item) => item.variable)
    .map(typeOption),
  ...typeSystem.canonical.resources
    .filter((item) => item.variable)
    .map(typeOption),
];

const RUST_OPTIONS: TypeOption[] = typeSystem.rustTypes.map(typeOption);

const RUST_CONTAINERS = new Set(
  typeSystem.rustTypes
    .filter((item) => item.kind === "container")
    .map((item) => item.name),
);
const CANONICAL_CONTAINERS = new Set(
  typeSystem.canonical.containers.map((item) => item.name),
);

export function isContainerTypeNode(
  node: TypeNode,
  mode: VariableTypePickerMode,
): boolean {
  return (mode === "canonical" ? CANONICAL_CONTAINERS : RUST_CONTAINERS).has(node.name);
}

export function defaultChildTypeNode(mode: VariableTypePickerMode): TypeNode {
  return {
    name: mode === "rust" ? typeSystem.defaults.rust : typeSystem.defaults.canonical,
    args: [],
  };
}

export function defaultRootTypeNode(mode: VariableTypePickerMode): TypeNode {
  return {
    name: mode === "rust" ? typeSystem.defaults.rust : typeSystem.defaults.canonical,
    args: [],
  };
}

export function typeOptionsFor(
  mode: VariableTypePickerMode,
  allowResource: boolean,
): TypeOption[] {
  const options = mode === "rust" ? RUST_OPTIONS : CANONICAL_OPTIONS;
  return allowResource ? options : options.filter((option) => option.value !== "queue");
}

export function filterTypeOptions(
  options: TypeOption[],
  query: string,
): TypeOption[] {
  const trimmed = query.trim().toLowerCase();
  if (!trimmed) return options;
  return options.filter((option) => {
    const haystack = [
      option.value,
      option.label,
      option.description,
      ...option.keywords,
    ]
      .join(" ")
      .toLowerCase();
    return haystack.includes(trimmed);
  });
}

export function parseCanonicalTypeTree(text: string): TypeNode | null {
  const trimmed = text.trim();
  if (!trimmed) return null;
  const parsed = parsePinType(trimmed);
  if (!parsed.ok) return null;
  if (parsed.type.kind === "callable" || parsed.type.kind === "job") {
    return null;
  }
  const convert = (node: { kind: string; args: { kind: string; args: unknown[] }[] }): TypeNode => ({
    name: node.kind,
    args: node.args.map((arg) => convert(arg as { kind: string; args: { kind: string; args: unknown[] }[] })),
  });
  return convert(parsed.type);
}

export function formatCanonicalTypeTree(node: TypeNode): string {
  if (node.name === "list") {
    const child = node.args[0] ?? defaultChildTypeNode("canonical");
    return `list<${formatCanonicalTypeTree(child)}>`;
  }
  if (node.name === "map") {
    const child = node.args[0] ?? defaultChildTypeNode("canonical");
    return `map<string, ${formatCanonicalTypeTree(child)}>`;
  }
  return node.name;
}

class RustTypeTreeParser {
  private pos = 0;

  constructor(private readonly text: string) {}

  parse(): TypeNode | null {
    try {
      const node = this.parseType();
      this.skipWs();
      return this.pos === this.text.length ? node : null;
    } catch {
      return null;
    }
  }

  private skipWs(): void {
    while (this.pos < this.text.length && /\s/.test(this.text[this.pos])) {
      this.pos += 1;
    }
  }

  private identifier(): string {
    this.skipWs();
    const start = this.pos;
    while (this.pos < this.text.length && /[A-Za-z0-9_]/.test(this.text[this.pos])) {
      this.pos += 1;
    }
    if (start === this.pos) throw new Error("expected identifier");
    return this.text.slice(start, this.pos);
  }

  private expect(char: string): void {
    this.skipWs();
    if (this.text[this.pos] !== char) throw new Error(`expected ${char}`);
    this.pos += 1;
  }

  private parseType(): TypeNode {
    this.skipWs();
    if (this.text[this.pos] === "&") {
      this.pos += 1;
      this.skipWs();
      if (this.text[this.pos] === "'") {
        this.pos += 1;
        while (this.pos < this.text.length && /[A-Za-z0-9_]/.test(this.text[this.pos])) {
          this.pos += 1;
        }
      }
      const inner = this.parseType();
      return inner.name === "str" || inner.name === "&str"
        ? { name: "&str", args: [] }
        : inner;
    }
    const name = this.identifier();
    if (name === "Vec" || name === "list") {
      this.expect("<");
      const inner = this.parseType();
      this.expect(">");
      return { name: "Vec", args: [inner] };
    }
    if (name === "HashMap" || name === "BTreeMap" || name === "map") {
      this.expect("<");
      const key = this.parseType();
      if (!["String", "&str", "str", "string"].includes(key.name)) {
        throw new Error("map keys must be String");
      }
      this.expect(",");
      const inner = this.parseType();
      this.expect(">");
      return { name: name === "BTreeMap" ? "BTreeMap" : "HashMap", args: [inner] };
    }
    return { name, args: [] };
  }
}

export function parseRustTypeTree(text: string): TypeNode | null {
  return new RustTypeTreeParser(text).parse();
}

export function formatRustTypeTree(node: TypeNode): string {
  if (node.name === "Vec") {
    const child = node.args[0] ?? defaultChildTypeNode("rust");
    return `Vec<${formatRustTypeTree(child)}>`;
  }
  if (node.name === "HashMap" || node.name === "BTreeMap") {
    const child = node.args[0] ?? defaultChildTypeNode("rust");
    return `${node.name}<String, ${formatRustTypeTree(child)}>`;
  }
  return node.name;
}

export function parseTypeTree(
  mode: VariableTypePickerMode,
  text: string,
): TypeNode | null {
  return mode === "rust"
    ? parseRustTypeTree(text)
    : parseCanonicalTypeTree(text);
}

export function formatTypeTree(
  mode: VariableTypePickerMode,
  node: TypeNode,
): string {
  return mode === "rust"
    ? formatRustTypeTree(node)
    : formatCanonicalTypeTree(node);
}

export function replaceNodeAtPath(
  root: TypeNode,
  path: string,
  replacement: TypeNode,
): TypeNode {
  const segments = path.split(".").slice(1);
  if (segments.length === 0) return replacement;
  const update = (node: TypeNode, index: number): TypeNode => {
    const segment = segments[index];
    const childIndex = Number(segment);
    const child = node.args[childIndex] ?? defaultChildTypeNode("canonical");
    const nextChild = index === segments.length - 1
      ? replacement
      : update(child, index + 1);
    const args = [...node.args];
    args[childIndex] = nextChild;
    return { ...node, args };
  };
  return update(root, 0);
}

export function nodeAtPath(root: TypeNode, path: string): TypeNode | null {
  let current: TypeNode | undefined = root;
  for (const segment of path.split(".").slice(1)) {
    current = current?.args[Number(segment)];
    if (!current) return null;
  }
  return current ?? null;
}

export function containerSyntax(
  mode: VariableTypePickerMode,
  name: string,
): { prefix: string; suffix: string } | null {
  if (mode === "canonical") {
    if (name === "list") return { prefix: "<", suffix: ">" };
    if (name === "map") return { prefix: "<string, ", suffix: ">" };
    return null;
  }
  if (name === "Vec") return { prefix: "<", suffix: ">" };
  if (name === "HashMap" || name === "BTreeMap") {
    return { prefix: "<String, ", suffix: ">" };
  }
  return null;
}
