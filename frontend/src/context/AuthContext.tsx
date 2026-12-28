import { createContext, useCallback, useContext, useEffect, useState, type ReactNode } from "react";
import { fetchCurrentSession, login as apiLogin, logout as apiLogout } from "../lib/api";
import type { AccountType, AuthUser } from "../types/api";

interface AuthContextValue {
  user: AuthUser | null;
  loading: boolean;
  refreshSession: () => Promise<AuthUser | null>;
  signIn: (email: string, password: string, accountType: AccountType) => Promise<AuthUser>;
  signOut: () => Promise<void>;
}

const AuthContext = createContext<AuthContextValue | null>(null);

export function AuthProvider({ children }: { children: ReactNode }) {
  const [user, setUser] = useState<AuthUser | null>(null);
  const [loading, setLoading] = useState(true);

  const refreshSession = useCallback(async () => {
    const activeUser = await fetchCurrentSession();
    setUser(activeUser);
    return activeUser;
  }, []);

  useEffect(() => {
    let mounted = true;
    void fetchCurrentSession().then((activeUser) => {
      if (mounted) {
        setUser(activeUser);
        setLoading(false);
      }
    });
    return () => {
      mounted = false;
    };
  }, []);

  const signIn = useCallback(async (email: string, password: string, accountType: AccountType) => {
    const loggedUser = await apiLogin({ email, password, account_type: accountType });
    setUser(loggedUser);
    return loggedUser;
  }, []);

  const signOut = useCallback(async () => {
    await apiLogout();
    setUser(null);
  }, []);

  return (
    <AuthContext.Provider value={{ user, loading, refreshSession, signIn, signOut }}>
      {children}
    </AuthContext.Provider>
  );
}

export function useAuth(): AuthContextValue {
  const ctx = useContext(AuthContext);
  if (!ctx) {
    throw new Error("useAuth must be used inside AuthProvider");
  }
  return ctx;
}
