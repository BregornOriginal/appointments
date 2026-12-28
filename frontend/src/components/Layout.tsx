import { Link, useNavigate } from "react-router";
import type { ReactNode } from "react";
import { useAuth } from "../context/AuthContext";
import { DEFAULT_LOCALE, getDictionary } from "../i18n";

export function Layout({ children }: { children: ReactNode }) {
  const t = getDictionary(DEFAULT_LOCALE);
  const { user, signOut } = useAuth();
  const navigate = useNavigate();

  async function handleLogout() {
    navigate("/", { replace: true });
    await signOut();
  }

  return (
    <div lang={DEFAULT_LOCALE} className="min-h-screen bg-slate-50 text-slate-900">
      <header className="border-b border-slate-200 bg-white">
        <div className="mx-auto flex max-w-6xl flex-wrap items-center justify-between gap-4 px-6 py-4">
          <div className="flex items-center gap-6">
            <Link to="/" className="text-base font-semibold tracking-tight text-sky-800">
              KineTurnos
            </Link>
            <nav aria-label="Navegación principal" className="flex flex-wrap items-center gap-4 text-sm">
              <Link to="/" className="text-slate-600 hover:text-slate-900">
                {t.nav.home}
              </Link>
              {user?.account_type === "patient" && (
                <Link to="/paciente" className="font-medium text-sky-700 hover:text-sky-900">
                  {t.nav.patientPortal}
                </Link>
              )}
              {user?.account_type === "clinic_staff" && (
                <Link to="/institucional" className="font-medium text-sky-700 hover:text-sky-900">
                  {t.nav.institutionalPortal}
                </Link>
              )}
              {user?.account_type === "platform_staff" && (
                <Link to="/admin" className="font-medium text-sky-700 hover:text-sky-900">
                  {t.nav.adminPortal}
                </Link>
              )}
              {user && (
                <Link to="/cuenta" className="text-slate-600 hover:text-slate-900">
                  {t.nav.accountSecurity}
                </Link>
              )}
            </nav>
          </div>

          <div className="flex items-center gap-3 text-sm">
            {user ? (
              <>
                <span className="rounded-full bg-slate-100 px-3 py-1 text-xs font-medium text-slate-700">
                  {user.email} · {t.accountTypes[user.account_type]}
                </span>
                <button
                  type="button"
                  onClick={handleLogout}
                  className="rounded-lg border border-slate-300 bg-white px-3 py-1.5 font-medium text-slate-700 hover:bg-slate-100"
                >
                  {t.nav.logout}
                </button>
              </>
            ) : (
              <>
                <Link
                  to="/ingresar"
                  className="rounded-lg border border-slate-300 bg-white px-3 py-1.5 font-medium text-slate-700 hover:bg-slate-100"
                >
                  {t.nav.login}
                </Link>
                <Link
                  to="/registro"
                  className="rounded-lg bg-sky-700 px-3 py-1.5 font-medium text-white hover:bg-sky-800"
                >
                  {t.nav.register}
                </Link>
              </>
            )}
          </div>
        </div>
      </header>

      <main className="mx-auto max-w-6xl px-6 py-8">{children}</main>
    </div>
  );
}
