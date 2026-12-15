// Тестовый MCP-сервер без зависимостей: JSON-RPC 2.0 поверх stdio, по строке
// на сообщение (newline-delimited). Нужен, чтобы смотреть настройки MCP-записи
// и проверять handshake/инструменты без внешних пакетов.
// Инструменты: echo (вернуть текст), add (сумма чисел), now (время сервера).

const PROTOCOL = "2024-11-05";

const TOOLS = [
  {
    name: "echo",
    description: "Вернуть текст как есть — проверка связи и форматирования ответа.",
    inputSchema: {
      type: "object",
      properties: { text: { type: "string", description: "текст для возврата" } },
      required: ["text"],
    },
  },
  {
    name: "add",
    description: "Сложить два числа и вернуть сумму.",
    inputSchema: {
      type: "object",
      properties: { a: { type: "number", description: "слагаемое" }, b: { type: "number", description: "слагаемое" } },
      required: ["a", "b"],
    },
  },
  {
    name: "now",
    description: "Время сервера в ISO-формате.",
    inputSchema: { type: "object", properties: {} },
  },
];

function send(msg) {
  process.stdout.write(JSON.stringify(msg) + "\n");
}
function reply(id, result) {
  send({ jsonrpc: "2.0", id, result });
}
function fail(id, message) {
  send({ jsonrpc: "2.0", id, error: { code: -32000, message } });
}

function handle(msg) {
  const { id, method, params } = msg;
  if (method === "initialize") {
    return reply(id, {
      protocolVersion: PROTOCOL,
      capabilities: { tools: {} },
      serverInfo: { name: "demo-echo", version: "0.1.0" },
    });
  }
  if (typeof method === "string" && method.startsWith("notifications/")) return;
  if (method === "tools/list") return reply(id, { tools: TOOLS });
  if (method === "tools/call") {
    const { name, arguments: a = {} } = params ?? {};
    try {
      if (name === "echo") return reply(id, { content: [{ type: "text", text: String(a.text ?? "") }] });
      if (name === "add") return reply(id, { content: [{ type: "text", text: String(Number(a.a) + Number(a.b)) }] });
      if (name === "now") return reply(id, { content: [{ type: "text", text: new Date().toISOString() }] });
      return fail(id, `нет инструмента: ${name}`);
    } catch (e) {
      return fail(id, String((e && e.message) || e));
    }
  }
  if (id !== undefined) return fail(id, `метод не поддерживается: ${method}`);
}

let buf = "";
process.stdin.setEncoding("utf8");
process.stdin.on("data", (chunk) => {
  buf += chunk;
  let idx;
  while ((idx = buf.indexOf("\n")) >= 0) {
    const line = buf.slice(0, idx).trim();
    buf = buf.slice(idx + 1);
    if (!line) continue;
    let msg;
    try {
      msg = JSON.parse(line);
    } catch {
      continue;
    }
    handle(msg);
  }
});