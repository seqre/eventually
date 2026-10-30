import { createDecipheriv, createECDH, createHmac, randomBytes, type ECDH } from "node:crypto";
import { createServer, type Server } from "node:http";
import type { AddressInfo } from "node:net";

import { expect, type BrowserContext, type Page } from "@playwright/test";

// Push without a real push service: a stand-in on this machine keeps what the server pushes, a
// browser's subscription points at it with keys the test holds, and the test decrypts a push and
// hands it to the service worker as the browser would.

/** A stand-in push service on this machine: it keeps the bodies pushed to it. */
export async function pushService(): Promise<{ server: Server; url: string; pushes: Buffer[] }> {
  const pushes: Buffer[] = [];
  const server = createServer((req, res) => {
    const chunks: Buffer[] = [];
    req.on("data", (chunk: Buffer) => chunks.push(chunk));
    req.on("end", () => {
      pushes.push(Buffer.concat(chunks));
      res.writeHead(201).end();
    });
  });
  await new Promise<void>((resolve) => server.listen(0, "127.0.0.1", resolve));
  const { port } = server.address() as AddressInfo;
  return { server, url: `http://127.0.0.1:${port}/push/digests`, pushes };
}

const hmac = (key: Buffer, data: Buffer) => createHmac("sha256", key).update(data).digest();

/** A browser's keys for its push subscription. */
export type BrowserKeys = { browserKey: ECDH; auth: Buffer };

/** Decrypts a push the way the browser does (RFC 8291, aes128gcm). */
export function decrypt(body: Buffer, { browserKey, auth }: BrowserKeys): string {
  const salt = body.subarray(0, 16);
  const idLength = body[20];
  const serverKey = body.subarray(21, 21 + idLength);
  const content = body.subarray(21 + idLength);
  const shared = browserKey.computeSecret(serverKey);
  const info = Buffer.concat([Buffer.from("WebPush: info\0"), browserKey.getPublicKey(), serverKey, Buffer.from([1])]);
  const ikm = hmac(hmac(auth, shared), info);
  const prk = hmac(salt, ikm);
  const cek = hmac(prk, Buffer.from("Content-Encoding: aes128gcm\0\x01")).subarray(0, 16);
  const nonce = hmac(prk, Buffer.from("Content-Encoding: nonce\0\x01")).subarray(0, 12);
  const decipher = createDecipheriv("aes-128-gcm", cek, nonce);
  decipher.setAuthTag(content.subarray(content.length - 16));
  const padded = Buffer.concat([decipher.update(content.subarray(0, content.length - 16)), decipher.final()]);
  // the record ends with a 2 and any padding zeros
  return padded.subarray(0, padded.lastIndexOf(2)).toString();
}

const b64url = (bytes: Buffer) => bytes.toString("base64url");

/**
 * Makes `context` a device that can get pushes: notifications are allowed, and since headless
 * Chromium has no push service of its own, subscribing hands out a subscription to `endpoint`,
 * with keys this test can decrypt with.
 */
export async function pushDevice(context: BrowserContext, endpoint: string): Promise<BrowserKeys> {
  const browserKey = createECDH("prime256v1");
  browserKey.generateKeys();
  const auth = randomBytes(16);
  await context.grantPermissions(["notifications"]);
  await context.addInitScript(
    ({ endpoint, p256dh, auth }) => {
      // kept across page loads, as the browser keeps a real one
      const stored = "e2e.push-subscription";
      const make = (key: number[]) => {
        const made = Object.create(PushSubscription.prototype);
        Object.defineProperties(made, {
          endpoint: { value: endpoint },
          options: { value: { applicationServerKey: new Uint8Array(key).buffer, userVisibleOnly: true } },
          toJSON: { value: () => ({ endpoint, expirationTime: null, keys: { p256dh, auth } }) },
          unsubscribe: { value: async () => { localStorage.removeItem(stored); return true; } },
        });
        return made as PushSubscription;
      };
      PushManager.prototype.subscribe = async function (options) {
        const key = Array.from(new Uint8Array(options?.applicationServerKey as ArrayBuffer));
        localStorage.setItem(stored, JSON.stringify(key));
        return make(key);
      };
      PushManager.prototype.getSubscription = async function () {
        const key = localStorage.getItem(stored);
        return key ? make(JSON.parse(key)) : null;
      };
    },
    { endpoint, p256dh: b64url(browserKey.getPublicKey()), auth: b64url(auth) },
  );
  return { browserKey, auth };
}

/** Hands a decrypted push to the service worker of `page`'s origin, as the browser would. */
export async function deliver(page: Page, message: string) {
  const cdp = await page.context().newCDPSession(page);
  const registrations: { registrationId: string; scopeURL: string }[] = [];
  cdp.on("ServiceWorker.workerRegistrationUpdated", ({ registrations: updated }) => registrations.push(...updated));
  await cdp.send("ServiceWorker.enable");
  await expect.poll(() => registrations.length).toBeGreaterThan(0);
  await cdp.send("ServiceWorker.deliverPushMessage", {
    origin: new URL(page.url()).origin,
    registrationId: registrations[0].registrationId,
    data: message,
  });
}

/** The notifications the service worker shows. */
export function shown(page: Page): Promise<{ title: string; body: string }[]> {
  return page.evaluate(async () => {
    const registration = await navigator.serviceWorker.ready;
    return (await registration.getNotifications()).map((n) => ({ title: n.title, body: n.body }));
  });
}
