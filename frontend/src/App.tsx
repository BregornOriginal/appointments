import { DEFAULT_LOCALE, getDictionary } from "./i18n";

export function App() {
  const t = getDictionary(DEFAULT_LOCALE);

  return (
    <main lang={DEFAULT_LOCALE} className="mx-auto max-w-5xl px-6 py-12">
      <header className="space-y-3">
        <p className="text-xs font-semibold uppercase tracking-wider text-sky-700">
          {t.app.badge}
        </p>
        <h1 className="text-3xl font-semibold tracking-tight text-slate-900">
          {t.app.title}
        </h1>
        <p className="max-w-3xl text-slate-600">{t.app.subtitle}</p>
      </header>

      <section
        aria-label="Portales de la plataforma"
        className="mt-10 grid gap-6 md:grid-cols-3"
      >
        <article className="rounded-xl border border-slate-200 bg-white p-6 shadow-sm">
          <h2 className="text-lg font-semibold text-slate-900">
            {t.portals.patient.title}
          </h2>
          <p className="mt-2 text-sm text-slate-600">
            {t.portals.patient.description}
          </p>
        </article>

        <article className="rounded-xl border border-slate-200 bg-white p-6 shadow-sm">
          <h2 className="text-lg font-semibold text-slate-900">
            {t.portals.institutional.title}
          </h2>
          <p className="mt-2 text-sm text-slate-600">
            {t.portals.institutional.description}
          </p>
        </article>

        <article className="rounded-xl border border-slate-200 bg-white p-6 shadow-sm">
          <h2 className="text-lg font-semibold text-slate-900">
            {t.portals.admin.title}
          </h2>
          <p className="mt-2 text-sm text-slate-600">
            {t.portals.admin.description}
          </p>
        </article>
      </section>

      <footer className="mt-8 rounded-lg bg-slate-50 p-4 text-sm text-slate-600">
        {t.status.note}
      </footer>
    </main>
  );
}
