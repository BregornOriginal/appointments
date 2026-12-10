/* eslint-disable react-hooks/immutability */
import Keycloak, { type KeycloakInstance } from "keycloak-js";
import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useRef,
  useState,
} from "react";

export type AuthStatus = "initializing" | "anonymous" | "provisioning" | "authenticated" | "error";
export interface AuthContextValue {
  status: AuthStatus;
  userId?: string;
  error?: string;
  login(): Promise<void>;
  register(): Promise<void>;
  logout(): Promise<void>;
  retryProvision(): Promise<void>;
  getToken(): Promise<string | undefined>;
  invalidateIfCurrent(token: string): void;
}

const AuthContext = createContext<AuthContextValue | undefined>(undefined);
let singleton: KeycloakInstance | undefined;
let initialization: Promise<boolean> | undefined;

function keycloak(): KeycloakInstance {
  return (singleton ??= new Keycloak({
    url: import.meta.env.VITE_KEYCLOAK_URL ?? "http://localhost:8180",
    realm: import.meta.env.VITE_KEYCLOAK_REALM ?? "bookflow-local",
    clientId: import.meta.env.VITE_KEYCLOAK_CLIENT_ID ?? "bookflow-web",
  }));
}

async function initialize(client: KeycloakInstance): Promise<boolean> {
  return (initialization ??= client.init({
    onLoad: "check-sso",
    pkceMethod: "S256",
    checkLoginIframe: false,
  }));
}

export function AuthProvider({ children }: { children: React.ReactNode }) {
  const client = useMemo(() => keycloak(), []);
  const generation = useRef(0);
  const [status, setStatus] = useState<AuthStatus>("initializing");
  const [userId, setUserId] = useState<string>();
  const [error, setError] = useState<string>();
  const refreshRef = useRef<Promise<boolean> | undefined>(undefined);

  const provision = useCallback(async () => {
    if (!client.authenticated || !client.token) {
      setUserId(undefined);
      setStatus("anonymous");
      setError("La sesión autenticada no está disponible.");
      return;
    }
    const current = ++generation.current;
    setStatus("provisioning");
    setError(undefined);
    try {
      const refresh = refreshRef.current ?? client.updateToken(30);
      if (!refreshRef.current) refreshRef.current = refresh;
      try {
        await refresh;
      } finally {
        if (refreshRef.current === refresh) refreshRef.current = undefined;
      }
      if (current !== generation.current || !client.authenticated || !client.token) return;
      const token = client.token;
      const response = await fetch("/api/v1/me/provision", {
        method: "POST",
        headers: { authorization: `Bearer ${token}` },
      });
      const payload = await response.json().catch(() => ({}));
      if (response.status !== 200 && response.status !== 201)
        throw new Error(payload.error?.message ?? "No se pudo aprovisionar la cuenta.");
      const provisionedUserId = payload.data?.user_id ?? payload.user_id;
      if (
        typeof provisionedUserId !== "string" ||
        !/^[0-9a-f]{8}-[0-9a-f]{4}-[1-5][0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/i.test(
          provisionedUserId,
        )
      ) {
        throw new Error("La respuesta de aprovisionamiento no contiene un UserId válido.");
      }
      if (current === generation.current) {
        setUserId(provisionedUserId);
        setStatus("authenticated");
      }
    } catch (cause) {
      if (current === generation.current) {
        setStatus("error");
        setError(cause instanceof Error ? cause.message : "No se pudo aprovisionar la cuenta.");
      }
    }
  }, [client]);

  // keycloak-js requires lifecycle callbacks to be assigned after construction.
  useEffect(() => {
    // keycloak-js exposes lifecycle callbacks as mutable integration points.
    client.onAuthLogout = () => {
      generation.current += 1;
      setUserId(undefined);
      setStatus("anonymous");
    };
    client.onAuthRefreshError = () => {
      generation.current += 1;
      setUserId(undefined);
      setStatus("anonymous");
      setError("La sesión expiró. Iniciá sesión nuevamente.");
    };
    client.onAuthError = () => {
      generation.current += 1;
      setUserId(undefined);
      setStatus("error");
      setError("No se pudo completar la autenticación.");
    };
    let active = true;
    initialize(client)
      .then((authenticated) => {
        if (!active) return;
        if (authenticated) void provision();
        else setStatus("anonymous");
      })
      .catch((cause) => {
        if (active) {
          setStatus("error");
          setError(cause instanceof Error ? cause.message : "No se pudo iniciar autenticación.");
        }
      });
    return () => {
      active = false;
      client.onAuthLogout = undefined;
      client.onAuthRefreshError = undefined;
      client.onAuthError = undefined;
    };
  }, [client, provision]);

  const login = useCallback(async () => {
    try {
      await client.login();
    } catch (cause) {
      setStatus("error");
      setError(errorMessage(cause));
    }
  }, [client]);
  const register = useCallback(async () => {
    try {
      await client.register();
    } catch (cause) {
      setStatus("error");
      setError(errorMessage(cause));
    }
  }, [client]);
  const logout = useCallback(async () => {
    generation.current += 1;
    refreshRef.current = undefined;
    const idTokenHint = client.idToken;
    client.clearToken();
    setUserId(undefined);
    setError(undefined);
    setStatus("anonymous");
    try {
      // keycloak-js derives `id_token_hint` from its current idToken. Restore only
      // that non-access credential for the remote end-session URL, then clear it.
      if (idTokenHint) client.idToken = idTokenHint;
      await client.logout({ redirectUri: window.location.origin });
    } catch (cause) {
      // Local access stays invalidated even when the remote end-session call fails.
      setStatus("anonymous");
      setError(errorMessage(cause));
    } finally {
      client.clearToken();
    }
  }, [client]);
  const retryProvision = useCallback(() => {
    if (client.authenticated && client.token) return provision();
    setError("La sesión autenticada no está disponible.");
    return Promise.resolve();
  }, [client, provision]);
  const getToken = useCallback(async () => {
    if (!client.authenticated || !client.token || status !== "authenticated") return undefined;
    const requestedGeneration = generation.current;
    try {
      const refresh = refreshRef.current ?? client.updateToken(30);
      if (!refreshRef.current) refreshRef.current = refresh;
      try {
        await refresh;
      } finally {
        if (refreshRef.current === refresh) refreshRef.current = undefined;
      }
      if (requestedGeneration !== generation.current || !client.authenticated) return undefined;
      return client.token;
    } catch {
      if (requestedGeneration === generation.current) {
        generation.current += 1;
        setUserId(undefined);
        setStatus("anonymous");
        setError("La sesión expiró. Iniciá sesión nuevamente.");
      }
      return undefined;
    }
  }, [client, status]);
  const invalidateIfCurrent = useCallback(
    (token: string) => {
      if (client.token !== token) return;
      generation.current += 1;
      setUserId(undefined);
      setStatus("anonymous");
    },
    [client],
  );

  return (
    <AuthContext.Provider
      value={{
        status,
        userId,
        error,
        login,
        register,
        logout,
        retryProvision,
        getToken,
        invalidateIfCurrent,
      }}
    >
      {children}
    </AuthContext.Provider>
  );
}

function errorMessage(cause: unknown): string {
  return cause instanceof Error ? cause.message : "No se pudo completar la autenticación.";
}

export function useAuth(): AuthContextValue {
  const value = useContext(AuthContext);
  if (!value) throw new Error("useAuth must be used inside AuthProvider");
  return value;
}
