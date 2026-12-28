import { useEffect, useState, type FormEvent } from "react";
import { Link, useSearchParams } from "react-router";
import { confirmEmail } from "../lib/api";
import { ApiClientError } from "../lib/apiClient";

export function VerifyEmailPage() {
  const [searchParams] = useSearchParams();
  const initialToken = searchParams.get("token") ?? "";
  const [token, setToken] = useState(initialToken);
  const [status, setStatus] = useState<"idle" | "loading" | "success" | "error">("idle");
  const [message, setMessage] = useState<string | null>(null);
  const [accountType, setAccountType] = useState<string>("patient");

  async function verify(rawToken: string) {
    setStatus("loading");
    setMessage(null);
    try {
      const res = await confirmEmail(rawToken);
      setStatus("success");
      setAccountType(res.account_type);
      setMessage(res.message);
    } catch (err) {
      setStatus("error");
      setMessage(err instanceof ApiClientError ? err.message : "No se pudo verificar el correo.");
    }
  }

  useEffect(() => {
    if (initialToken) {
      void verify(initialToken);
    }
  }, [initialToken]);

  function handleSubmit(event: FormEvent) {
    event.preventDefault();
    void verify(token);
  }

  return (
    <div className="mx-auto max-w-md rounded-xl border border-slate-200 bg-white p-6 shadow-sm">
      <h1 className="text-xl font-semibold text-slate-900">Verificar correo electrónico</h1>

      {status === "loading" && <p className="mt-4 text-sm text-slate-600">Validando enlace...</p>}

      {status === "success" && (
        <div className="mt-4 space-y-4">
          <div className="rounded-lg border border-emerald-200 bg-emerald-50 p-4 text-sm text-emerald-900">
            {message}
          </div>
          <Link
            to={`/ingresar?tipo=${encodeURIComponent(accountType)}`}
            className="inline-block rounded-lg bg-sky-700 px-4 py-2 text-sm font-medium text-white hover:bg-sky-800"
          >
            Iniciar sesión ahora
          </Link>
        </div>
      )}

      {status !== "success" && (
        <form onSubmit={handleSubmit} className="mt-4 space-y-4">
          <div>
            <label htmlFor="verify-token" className="block text-sm font-medium text-slate-700">
              Token de verificación
            </label>
            <input
              id="verify-token"
              required
              value={token}
              onChange={(e) => setToken(e.target.value)}
              className="mt-1 w-full rounded-lg border border-slate-300 px-3 py-2 text-sm"
            />
          </div>
          {status === "error" && message && (
            <div role="alert" className="rounded-lg border border-rose-200 bg-rose-50 p-3 text-sm text-rose-800">
              {message}
            </div>
          )}
          <button
            type="submit"
            disabled={status === "loading"}
            className="w-full rounded-lg bg-sky-700 px-4 py-2 text-sm font-medium text-white hover:bg-sky-800"
          >
            Verificar correo
          </button>
        </form>
      )}
    </div>
  );
}
