/* eslint-disable react-hooks/immutability */
import { act, createElement, StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { vi } from "vitest";

const keycloak = vi.hoisted(() => ({
  authenticated: true,
  token: "access-token",
  init: vi.fn().mockResolvedValue(true),
  updateToken: vi.fn(),
  login: vi.fn(),
  register: vi.fn(),
  logout: vi.fn().mockResolvedValue(undefined),
  clearToken: vi.fn(),
  idToken: "id-token",
  onAuthLogout: undefined,
  onAuthRefreshError: undefined,
  onAuthError: undefined,
}));
vi.mock("keycloak-js", () => ({
  default: class MockKeycloak {
    constructor() {
      return keycloak;
    }
  },
}));

import { AuthProvider, useAuth, type AuthContextValue } from "../auth/AuthProvider";

const observed: { current?: AuthContextValue } = {};
function Probe() {
  observed.current = useAuth();
  return null;
}
function response(status: number, userId = "11111111-1111-4111-8111-111111111111") {
  return {
    status,
    ok: status === 200 || status === 201,
    json: async () => ({ data: { user_id: userId } }),
  } as Response;
}
function mount(strict = false) {
  const root = createRoot(document.createElement("div"));
  const child = createElement(AuthProvider, null, createElement(Probe));
  act(() => root.render(strict ? createElement(StrictMode, null, child) : child));
  return root;
}

beforeEach(() => {
  keycloak.authenticated = true;
  keycloak.token = "access-token";
  keycloak.init.mockClear().mockResolvedValue(true);
  keycloak.updateToken.mockReset();
  keycloak.logout.mockClear().mockResolvedValue(undefined);
  keycloak.clearToken.mockClear();
  keycloak.idToken = "id-token";
  globalThis.fetch = vi.fn().mockResolvedValue(response(200));
});

test("initializes once under Strict Mode and provisions 200/201", async () => {
  const root = mount(true);
  await act(async () => undefined);
  expect(keycloak.init).toHaveBeenCalledTimes(1);
  expect(observed.current?.status).toBe("authenticated");
  (globalThis.fetch as ReturnType<typeof vi.fn>).mockResolvedValueOnce(response(201));
  await act(async () => observed.current?.retryProvision());
  expect(observed.current?.status).toBe("authenticated");
  root.unmount();
});

test("rejects invalid provisioning identity and recovers on retry", async () => {
  (globalThis.fetch as ReturnType<typeof vi.fn>).mockResolvedValueOnce(response(200, "invalid"));
  const root = mount();
  await act(async () => undefined);
  expect(observed.current?.status).toBe("error");
  (globalThis.fetch as ReturnType<typeof vi.fn>).mockResolvedValueOnce(response(200));
  await act(async () => observed.current?.retryProvision());
  expect(observed.current?.status).toBe("authenticated");
  root.unmount();
});

test("returns the current token for updateToken true and false", async () => {
  const root = mount();
  await act(async () => undefined);
  keycloak.updateToken.mockResolvedValueOnce(true).mockResolvedValueOnce(false);
  await expect(observed.current?.getToken()).resolves.toBe("access-token");
  await expect(observed.current?.getToken()).resolves.toBe("access-token");
  root.unmount();
});

test("invalidates the local session when renewal fails", async () => {
  const root = mount();
  await act(async () => undefined);
  keycloak.updateToken.mockRejectedValueOnce(new Error("expired"));
  await act(async () => {
    await expect(observed.current?.getToken()).resolves.toBeUndefined();
  });
  expect(observed.current?.status).toBe("anonymous");
  root.unmount();
});

test("logout invalidates pending renewal and clears the local token", async () => {
  const root = mount();
  await act(async () => undefined);
  let resolveRefresh!: (value: boolean) => void;
  keycloak.updateToken.mockReturnValueOnce(
    new Promise<boolean>((resolve) => {
      resolveRefresh = resolve;
    }),
  );
  const token = observed.current?.getToken();
  await act(async () => observed.current?.logout());
  resolveRefresh(true);
  await expect(token).resolves.toBeUndefined();
  expect(keycloak.clearToken).toHaveBeenCalledTimes(2);
  expect(keycloak.logout).toHaveBeenCalledWith({
    redirectUri: window.location.origin,
  });
  root.unmount();
});

test("keeps local access anonymous when remote logout fails", async () => {
  const root = mount();
  await act(async () => undefined);
  keycloak.logout.mockRejectedValueOnce(new Error("remote logout failed"));
  await act(async () => observed.current?.logout());
  expect(keycloak.clearToken).toHaveBeenCalledTimes(2);
  expect(observed.current?.status).toBe("anonymous");
  expect(observed.current?.error).toBe("remote logout failed");
  root.unmount();
});
