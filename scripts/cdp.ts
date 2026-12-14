/**
 * Minimal Chrome DevTools Protocol driver (no dependencies).
 *
 * Usa o Edge/Chrome já instalado via `--remote-debugging-port`, então não precisa
 * baixar browser nem rodar Node. Cobre o que o smoke test precisa: navegar,
 * executar JS, capturar console/exceções e screenshots.
 */

export interface ConsoleEntry {
  type: string;
  text: string;
}

export interface PageError {
  text: string;
}

type Listener = (method: string, params: any) => void;

export class Cdp {
  private ws!: WebSocket;
  private nextId = 1;
  private pending = new Map<number, { resolve: (v: any) => void; reject: (e: Error) => void }>();
  private listeners: Listener[] = [];
  private sessionId?: string;

  readonly console: ConsoleEntry[] = [];
  readonly errors: PageError[] = [];

  static async connect(port = 9222): Promise<Cdp> {
    const version = await fetch(`http://127.0.0.1:${port}/json/version`).then((r) => r.json());
    const cdp = new Cdp();
    await cdp.open(version.webSocketDebuggerUrl);
    return cdp;
  }

  private open(url: string): Promise<void> {
    return new Promise((resolve, reject) => {
      this.ws = new WebSocket(url);
      const timer = setTimeout(() => reject(new Error(`CDP: timeout conectando em ${url}`)), 10_000);
      this.ws.onopen = () => {
        clearTimeout(timer);
        resolve();
      };
      this.ws.onerror = () => {
        clearTimeout(timer);
        reject(new Error('CDP: erro de websocket'));
      };
      this.ws.onmessage = (event) => {
        const msg = JSON.parse(String(event.data));
        if (msg.id && this.pending.has(msg.id)) {
          const { resolve, reject } = this.pending.get(msg.id)!;
          this.pending.delete(msg.id);
          if (msg.error) reject(new Error(`CDP ${msg.error.message}`));
          else resolve(msg.result);
          return;
        }
        if (msg.method) {
          this.handleEvent(msg.method, msg.params ?? {});
          for (const listener of this.listeners) listener(msg.method, msg.params ?? {});
        }
      };
    });
  }

  private handleEvent(method: string, params: any) {
    if (method === 'Runtime.consoleAPICalled' && ['error', 'warning', 'assert'].includes(params.type)) {
      const text = (params.args ?? [])
        .map((arg: any) => arg.value ?? arg.description ?? arg.type)
        .join(' ');
      this.console.push({ type: params.type, text });
    }
    if (method === 'Runtime.exceptionThrown') {
      const details = params.exceptionDetails ?? {};
      this.errors.push({
        text: details.exception?.description ?? details.text ?? 'unknown exception',
      });
    }
  }

  send(method: string, params: Record<string, unknown> = {}, sessionId?: string): Promise<any> {
    const id = this.nextId++;
    const payload: Record<string, unknown> = { id, method, params };
    const sid = sessionId ?? this.sessionId;
    if (sid) payload.sessionId = sid;
    return new Promise((resolve, reject) => {
      this.pending.set(id, { resolve, reject });
      this.ws.send(JSON.stringify(payload));
      setTimeout(() => {
        if (this.pending.has(id)) {
          this.pending.delete(id);
          reject(new Error(`CDP: timeout em ${method}`));
        }
      }, 30_000);
    });
  }

  async openPage(url: string, viewport = { width: 1440, height: 1100 }) {
    const { targetId } = await this.send('Target.createTarget', { url: 'about:blank' });
    const { sessionId } = await this.send('Target.attachToTarget', { targetId, flatten: true });
    this.sessionId = sessionId;
    await this.send('Page.enable');
    await this.send('Runtime.enable');
    await this.send('Emulation.setDeviceMetricsOverride', {
      width: viewport.width,
      height: viewport.height,
      deviceScaleFactor: 1,
      mobile: false,
    });

    const loaded = new Promise<void>((resolve) => {
      const off = (method: string) => {
        if (method === 'Page.loadEventFired') resolve();
      };
      this.listeners.push(off);
      setTimeout(resolve, 15_000);
    });
    // The first navigation on a cold headless browser can occasionally hang
    // past the command timeout. Retry once before failing the smoke run.
    try {
      await this.send('Page.navigate', { url });
    } catch {
      await new Promise((r) => setTimeout(r, 1500));
      await this.send('Page.navigate', { url });
    }
    await loaded;
    await this.waitFor('document.readyState === "complete"', 20_000);
  }

  /** Anexa a uma página já aberta (ex.: o webview do Tauri). */
  async attachToExisting(port: number, urlMatch: string) {
    const targets = (await fetch(`http://127.0.0.1:${port}/json/list`).then((r) => r.json())) as Array<{
      id: string;
      url?: string;
      type?: string;
    }>;
    const target = targets.find((t) => t.type === 'page' && (t.url ?? '').includes(urlMatch));
    if (!target) {
      throw new Error(`target não encontrado (${urlMatch}): ${targets.map((t) => t.url).join(', ')}`);
    }
    const { sessionId } = await this.send('Target.attachToTarget', {
      targetId: target.id,
      flatten: true,
    });
    this.sessionId = sessionId;
    await this.send('Page.enable');
    await this.send('Runtime.enable');
    return target.url;
  }

  async eval<T = unknown>(expression: string): Promise<T> {
    const result = await this.send('Runtime.evaluate', {
      expression,
      awaitPromise: true,
      returnByValue: true,
      userGesture: true,
    });
    if (result.exceptionDetails) {
      throw new Error(
        `eval falhou: ${result.exceptionDetails.exception?.description ?? result.exceptionDetails.text}`
      );
    }
    return result.result?.value as T;
  }

  /** Repetição com polling até a expressão virar verdadeira. */
  async waitFor(expression: string, timeoutMs = 8000, intervalMs = 100): Promise<void> {
    const deadline = Date.now() + timeoutMs;
    while (Date.now() < deadline) {
      if (await this.eval<boolean>(`!!(${expression})`)) return;
      await Bun.sleep(intervalMs);
    }
    throw new Error(`timeout esperando: ${expression}`);
  }

  async waitForSelector(selector: string, timeoutMs = 8000): Promise<void> {
    await this.waitFor(`document.querySelector(${JSON.stringify(selector)})`, timeoutMs);
  }

  async screenshot(path: string) {
    const { data } = await this.send('Page.captureScreenshot', {
      format: 'png',
      captureBeyondViewport: false,
    });
    await Bun.write(path, Buffer.from(data, 'base64'));
  }

  // ------------------------------------------------------------- helpers DOM

  count(selector: string) {
    return this.eval<number>(`document.querySelectorAll(${JSON.stringify(selector)}).length`);
  }

  text(selector: string) {
    return this.eval<string | null>(
      `(() => { const el = document.querySelector(${JSON.stringify(selector)}); return el ? el.textContent.trim() : null; })()`
    );
  }

  click(selector: string) {
    return this.eval<boolean>(
      `(() => { const el = document.querySelector(${JSON.stringify(selector)}); if (!el) return false; el.click(); return true; })()`
    );
  }

  clickText(text: string) {
    return this.eval<boolean>(
      `(() => {
        const el = [...document.querySelectorAll('button, a')].find((b) => b.textContent.trim() === ${JSON.stringify(text)});
        if (!el) return false;
        el.click();
        return true;
      })()`
    );
  }

  clickTextContains(text: string) {
    return this.eval<boolean>(
      `(() => {
        const el = [...document.querySelectorAll('button, a')].find((b) => b.textContent.includes(${JSON.stringify(text)}));
        if (!el) return false;
        el.click();
        return true;
      })()`
    );
  }

  /** Clica no item da sidebar pelo rótulo (ignora badges como "Vagas 3"). */
  clickNav(label: string) {
    return this.eval<boolean>(
      `(() => {
        const el = [...document.querySelectorAll('.nav-item')].find(
          (item) => item.querySelector('.nav-label')?.textContent.trim() === ${JSON.stringify(label)}
        );
        if (!el) return false;
        el.click();
        return true;
      })()`
    );
  }

  /** Preenche inputs/textarea disparando os eventos que o Vue escuta. */
  fill(selector: string, value: string) {
    return this.eval<string>(
      `(() => {
        const el = document.querySelector(${JSON.stringify(selector)});
        if (!el) throw new Error('elemento não encontrado: ${selector.replace(/"/g, '\\"')}');
        const proto = el instanceof HTMLTextAreaElement ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype;
        const setter = Object.getOwnPropertyDescriptor(proto, 'value').set;
        setter.call(el, ${JSON.stringify(value)});
        el.dispatchEvent(new Event('input', { bubbles: true }));
        el.dispatchEvent(new Event('change', { bubbles: true }));
        return el.value;
      })()`
    );
  }

  async close() {
    try {
      await this.send('Browser.close');
    } catch {
      /* ignore */
    }
    try {
      this.ws.close();
    } catch {
      /* ignore */
    }
  }

  /** Fecha apenas o socket (para não derrubar o webview do Tauri). */
  disconnect() {
    try {
      this.ws.close();
    } catch {
      /* ignore */
    }
  }
}
