import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useState,
  type ReactNode,
} from "react";
import {
  getMe,
  getSetupStatus,
  login as apiLogin,
  logout as apiLogout,
  setupOwner,
  type MeResponse,
  type SetupStatus,
} from "./api";

interface AuthContextValue {
  loading: boolean;
  setupStatus: SetupStatus | null;
  me: MeResponse | null;
  error: string | null;
  refresh(): Promise<void>;
  login(password: string): Promise<void>;
  setup(token: string, password: string): Promise<void>;
  logout(): Promise<void>;
}

const AuthContext = createContext<AuthContextValue | null>(null);

export function useAuth(): AuthContextValue {
  const value = useContext(AuthContext);
  if (!value) throw new Error("useAuth must be used inside AuthProvider");
  return value;
}

export function AuthProvider({ children }: { children: ReactNode }) {
  const [loading, setLoading] = useState(true);
  const [setupStatus, setSetupStatus] = useState<SetupStatus | null>(null);
  const [me, setMe] = useState<MeResponse | null>(null);
  const [error, setError] = useState<string | null>(null);

  const refresh = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const [status, identity] = await Promise.all([getSetupStatus(), getMe()]);
      setSetupStatus(status);
      setMe(identity);
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : "初始化失败");
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  const login = useCallback(
    async (password: string) => {
      setError(null);
      await apiLogin(password);
      await refresh();
    },
    [refresh]
  );

  const setup = useCallback(
    async (token: string, password: string) => {
      setError(null);
      await setupOwner(token, password);
      await refresh();
    },
    [refresh]
  );

  const logout = useCallback(async () => {
    await apiLogout();
    setMe(null);
  }, []);

  const value = useMemo<AuthContextValue>(
    () => ({ loading, setupStatus, me, error, refresh, login, setup, logout }),
    [loading, setupStatus, me, error, refresh, login, setup, logout]
  );

  return <AuthContext.Provider value={value}>{children}</AuthContext.Provider>;
}
