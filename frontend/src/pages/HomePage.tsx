import { useEffect, useState } from "react";
import { Link } from "react-router";
import { DEFAULT_LOCALE, getDictionary } from "../i18n";
import { listPublicClinics } from "../lib/api";
import type { PublicClinicSummary } from "../types/api";

export function HomePage() {
  const t = getDictionary(DEFAULT_LOCALE);
  const [query, setQuery] = useState("");
  const [clinics, setClinics] = useState<PublicClinicSummary[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let active = true;
    setLoading(true);
    setError(null);

    void listPublicClinics(query)
      .then((data) => {
        if (active) setClinics(data);
      })
      .catch(() => {
        if (active) setError("No pudimos cargar el directorio de clínicas en este momento.");
      })
      .finally(() => {
        if (active) setLoading(false);
      });

    return () => {
      active = false;
    };
  }, [query]);

  return (
    <div className="space-y-10">
      <header className="space-y-3">
        <p className="text-xs font-semibold uppercase tracking-wider text-sky-700">
          {t.app.badge}
        </p>
        <h1 className="text-3xl font-semibold tracking-tight text-slate-900">
          {t.app.title}
        </h1>
        <p className="max-w-3xl text-slate-600">{t.app.subtitle}</p>
      </header>

      <section aria-label="Portales de la plataforma" className="grid gap-6 md:grid-cols-3">
        <article className="flex flex-col justify-between rounded-xl border border-slate-200 bg-white p-6 shadow-sm">
          <div>
            <h2 className="text-lg font-semibold text-slate-900">{t.portals.patient.title}</h2>
            <p className="mt-2 text-sm text-slate-600">{t.portals.patient.description}</p>
          </div>
          <div className="mt-4 flex gap-3 text-sm">
            <Link to="/registro?tipo=patient" className="font-medium text-sky-700 hover:underline">
              Registrarme
            </Link>
            <Link to="/ingresar?tipo=patient" className="font-medium text-slate-700 hover:underline">
              Ingresar
            </Link>
          </div>
        </article>

        <article className="flex flex-col justify-between rounded-xl border border-slate-200 bg-white p-6 shadow-sm">
          <div>
            <h2 className="text-lg font-semibold text-slate-900">{t.portals.institutional.title}</h2>
            <p className="mt-2 text-sm text-slate-600">{t.portals.institutional.description}</p>
          </div>
          <div className="mt-4 flex gap-3 text-sm">
            <Link to="/registro?tipo=clinic_staff" className="font-medium text-sky-700 hover:underline">
              Registrar institución
            </Link>
            <Link to="/ingresar?tipo=clinic_staff" className="font-medium text-slate-700 hover:underline">
              Ingresar
            </Link>
          </div>
        </article>

        <article className="flex flex-col justify-between rounded-xl border border-slate-200 bg-white p-6 shadow-sm">
          <div>
            <h2 className="text-lg font-semibold text-slate-900">{t.portals.admin.title}</h2>
            <p className="mt-2 text-sm text-slate-600">{t.portals.admin.description}</p>
          </div>
          <div className="mt-4 text-sm">
            <Link to="/ingresar?tipo=platform_staff" className="font-medium text-slate-700 hover:underline">
              Acceso administrativo
            </Link>
          </div>
        </article>
      </section>

      <section aria-label="Clínicas publicadas" className="space-y-4">
        <div className="flex flex-wrap items-center justify-between gap-4">
          <div>
            <h2 className="text-xl font-semibold text-slate-900">Clínicas verificadas y publicadas</h2>
            <p className="text-sm text-slate-600">
              Acceso público sin iniciar sesión. Solo se muestran clínicas de organizaciones aprobadas y publicadas.
            </p>
          </div>
          <input
            type="search"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder="Buscar por nombre, ciudad o provincia..."
            aria-label="Buscar clínicas"
            className="w-full max-w-xs rounded-lg border border-slate-300 bg-white px-3 py-2 text-sm focus:border-sky-600 focus:outline-none"
          />
        </div>

        {loading && <p className="text-sm text-slate-500">Cargando clínicas publicadas...</p>}
        {error && (
          <div role="alert" className="rounded-lg border border-amber-200 bg-amber-50 p-3 text-sm text-amber-800">
            {error}
          </div>
        )}

        {!loading && !error && clinics.length === 0 && (
          <div className="rounded-xl border border-dashed border-slate-300 bg-white p-8 text-center text-sm text-slate-500">
            No se encontraron clínicas publicadas para tu búsqueda.
          </div>
        )}

        {!loading && clinics.length > 0 && (
          <div className="grid gap-4 md:grid-cols-2">
            {clinics.map((clinic) => (
              <article key={clinic.public_id} className="rounded-xl border border-slate-200 bg-white p-5 shadow-sm">
                <div className="flex items-start justify-between gap-3">
                  <div>
                    <h3 className="text-lg font-semibold text-slate-900">{clinic.name}</h3>
                    <p className="text-xs text-slate-500">
                      {[clinic.address_line, clinic.city, clinic.province].filter(Boolean).join(" · ")}
                    </p>
                  </div>
                  <span className="rounded-full bg-emerald-50 px-2.5 py-0.5 text-xs font-medium text-emerald-700">
                    {clinic.confirmation_mode === "automatic" ? "Confirmación automática" : "Confirmación manual"}
                  </span>
                </div>
                {clinic.description && (
                  <p className="mt-2 line-clamp-2 text-sm text-slate-600">{clinic.description}</p>
                )}
                <div className="mt-4">
                  <Link
                    to={`/clinicas/${clinic.slug}`}
                    className="inline-flex items-center rounded-lg bg-sky-700 px-3 py-1.5 text-xs font-medium text-white hover:bg-sky-800"
                  >
                    Ver profesionales y servicios
                  </Link>
                </div>
              </article>
            ))}
          </div>
        )}
      </section>

      <footer className="rounded-lg bg-slate-100 p-4 text-sm text-slate-600">{t.status.note}</footer>
    </div>
  );
}
