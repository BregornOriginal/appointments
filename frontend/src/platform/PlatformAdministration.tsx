/* eslint-disable react-hooks/set-state-in-effect */
import { useCallback, useEffect, useRef, useState, type FormEvent } from "react";
import { ApiError, createAccount } from "../api/client";
import {
  createAdminClinic,
  assignClinicOwner,
  getAdminClinic,
  listAdminClinicOwners,
  listEligibleOwners,
  getPlatformAuthority,
  listAdminClinics,
  publishAdminClinic,
  revokeClinicOwner,
  unpublishAdminClinic,
  type AdminClinic,
  type ClinicOwnerMembership,
  type EligibleOwner,
} from "../api/platformAdministration";
import { loadGeographicCatalog, type GeographicCatalog } from "../georef/catalog";
import { DirectoryProfileEditor } from "../operational/DirectoryProfileEditor";
import { useAuth } from "../auth/AuthProvider";

type AuthorityState = "anonymous" | "loading" | "authorized" | "forbidden" | "unavailable";

function roleLabel(role: string) {
  return (
    {
      owner: "Propietario",
      secretary: "Secretaría",
      professional: "Profesional",
    }[role] ?? role
  );
}

function ClinicOwnershipPanel({
  clinicId,
  generation,
  onForbidden,
}: {
  clinicId: string;
  generation: number;
  onForbidden: (generation: number) => void;
}) {
  const [owners, setOwners] = useState<ClinicOwnerMembership[]>([]);
  const [ownersCursor, setOwnersCursor] = useState<string | null>(null);
  const [ownersError, setOwnersError] = useState("");
  const [ownersFailedCursor, setOwnersFailedCursor] = useState<string | null>(null);
  const [ownersFailure, setOwnersFailure] = useState(false);
  const [ownersLoading, setOwnersLoading] = useState(false);
  const [prefix, setPrefix] = useState("");
  const [searchedPrefix, setSearchedPrefix] = useState<string | undefined>();
  const [eligible, setEligible] = useState<EligibleOwner[]>([]);
  const [eligibleCursor, setEligibleCursor] = useState<string | null>(null);
  const [eligibleError, setEligibleError] = useState("");
  const [eligibleFailedCursor, setEligibleFailedCursor] = useState<string | null>(null);
  const [eligibleFailure, setEligibleFailure] = useState(false);
  const [searchExecuted, setSearchExecuted] = useState(false);
  const [eligibleLoading, setEligibleLoading] = useState(false);
  const [mutationError, setMutationError] = useState("");
  const [success, setSuccess] = useState("");
  const [mutationPending, setMutationPending] = useState(false);
  const ownerRequest = useRef(0);
  const eligibleRequest = useRef(0);
  const mutationRequest = useRef(false);
  const ownersLoadingRequest = useRef(false);
  const eligibleLoadingRequest = useRef(false);
  const lifecycle = useRef(0);

  useEffect(() => {
    const request = ++ownerRequest.current;
    setOwners([]);
    setOwnersCursor(null);
    setOwnersError("");
    setOwnersFailedCursor(null);
    setOwnersFailure(false);
    setOwnersLoading(true);
    void listAdminClinicOwners(clinicId, 50)
      .then((page) => {
        if (request !== ownerRequest.current) return;
        setOwners(page.items);
        setOwnersCursor(page.next_cursor);
      })
      .catch((cause: unknown) => {
        if (request !== ownerRequest.current) return;
        if (cause instanceof ApiError && cause.status === 403) onForbidden(generation);
        else {
          setOwnersFailedCursor(null);
          setOwnersFailure(true);
          setOwnersError("No se pudieron cargar los propietarios.");
        }
      })
      .finally(() => {
        if (request === ownerRequest.current) setOwnersLoading(false);
      });
    return () => {
      ownerRequest.current += 1;
      eligibleRequest.current += 1;
      lifecycle.current += 1;
      mutationRequest.current = false;
      ownersLoadingRequest.current = false;
      eligibleLoadingRequest.current = false;
    };
  }, [clinicId, generation, onForbidden]);

  async function loadOwners(cursor?: string) {
    if (ownersLoadingRequest.current) return;
    const request = ++ownerRequest.current;
    ownersLoadingRequest.current = true;
    setOwnersLoading(true);
    setOwnersError("");
    try {
      const page = await listAdminClinicOwners(clinicId, 50, cursor);
      if (request !== ownerRequest.current) return;
      setOwners((current) => (cursor ? [...current, ...page.items] : page.items));
      setOwnersCursor(page.next_cursor);
      setOwnersFailedCursor(null);
      setOwnersFailure(false);
    } catch (cause) {
      if (request !== ownerRequest.current) return;
      if (cause instanceof ApiError && cause.status === 403) onForbidden(generation);
      else {
        setOwnersFailedCursor(cursor ?? null);
        setOwnersFailure(true);
        setOwnersError("No se pudieron cargar los propietarios.");
      }
    } finally {
      if (request === ownerRequest.current) {
        ownersLoadingRequest.current = false;
        setOwnersLoading(false);
      }
    }
  }

  async function searchEligible(cursor?: string) {
    if (eligibleLoadingRequest.current) return;
    const request = ++eligibleRequest.current;
    eligibleLoadingRequest.current = true;
    const normalized = searchedPrefix;
    setEligibleLoading(true);
    setEligibleError("");
    try {
      const page = await listEligibleOwners(50, cursor, normalized);
      if (request !== eligibleRequest.current) return;
      setEligible((current) => (cursor ? [...current, ...page.items] : page.items));
      setEligibleCursor(page.next_cursor);
      setEligibleFailedCursor(null);
      setEligibleFailure(false);
    } catch (cause) {
      if (request !== eligibleRequest.current) return;
      if (cause instanceof ApiError && cause.status === 403) onForbidden(generation);
      else {
        setEligibleFailedCursor(cursor ?? null);
        setEligibleFailure(true);
        setEligibleError("No se pudieron buscar usuarios elegibles.");
      }
    } finally {
      if (request === eligibleRequest.current) {
        eligibleLoadingRequest.current = false;
        setEligibleLoading(false);
      }
    }
  }

  function submitSearch() {
    if (eligibleLoadingRequest.current) return;
    const normalized = prefix.trim().toLowerCase();
    if (normalized && !/^[0-9a-f-]{1,36}$/.test(normalized)) {
      setEligibleError("El prefijo debe contener sólo caracteres hexadecimales y guiones.");
      return;
    }
    setSearchedPrefix(normalized || undefined);
    setEligible([]);
    setEligibleCursor(null);
    setEligibleError("");
    setEligibleFailure(false);
    setSearchExecuted(true);
    const request = ++eligibleRequest.current;
    eligibleLoadingRequest.current = true;
    setEligibleLoading(true);
    void listEligibleOwners(50, undefined, normalized || undefined)
      .then((page) => {
        if (request !== eligibleRequest.current) return;
        setEligible(page.items);
        setEligibleCursor(page.next_cursor);
        setEligibleFailedCursor(null);
        setEligibleFailure(false);
      })
      .catch((cause: unknown) => {
        if (request !== eligibleRequest.current) return;
        if (cause instanceof ApiError && cause.status === 403) onForbidden(generation);
        else {
          setEligibleFailedCursor(null);
          setEligibleFailure(true);
          setEligibleError("No se pudieron buscar usuarios elegibles.");
        }
      })
      .finally(() => {
        if (request === eligibleRequest.current) {
          eligibleLoadingRequest.current = false;
          setEligibleLoading(false);
        }
      });
  }

  async function refreshOwners(origin: number) {
    const request = ++ownerRequest.current;
    setOwnersLoading(true);
    try {
      const page = await listAdminClinicOwners(clinicId, 50);
      if (origin !== lifecycle.current || request !== ownerRequest.current) return;
      setOwners(page.items);
      setOwnersCursor(page.next_cursor);
      setOwnersError("");
      setOwnersFailedCursor(null);
      setOwnersFailure(false);
    } catch (cause) {
      if (origin !== lifecycle.current || request !== ownerRequest.current) return;
      if (cause instanceof ApiError && cause.status === 403) onForbidden(generation);
      else {
        setOwnersFailedCursor(null);
        setOwnersFailure(true);
        setOwnersError("La operación se confirmó, pero no se pudo actualizar la lista.");
      }
    } finally {
      if (origin === lifecycle.current && request === ownerRequest.current) setOwnersLoading(false);
    }
  }

  async function assignOwner(userId: string) {
    if (mutationRequest.current) return;
    if (
      !window.confirm(
        `¿Asignar como propietario a ${userId} en la clínica ${clinicId}? Se conservarán los roles operativos existentes.`,
      )
    )
      return;
    const origin = lifecycle.current;
    mutationRequest.current = true;
    setMutationPending(true);
    setMutationError("");
    setSuccess("");
    try {
      await assignClinicOwner(clinicId, userId);
      if (origin !== lifecycle.current) return;
      setSuccess("Propietario asignado correctamente.");
      await refreshOwners(origin);
    } catch (cause) {
      if (origin !== lifecycle.current) return;
      if (cause instanceof ApiError && cause.status === 403) onForbidden(generation);
      else if (cause instanceof ApiError && cause.status === 409)
        setMutationError("No se pudo asignar el propietario por un conflicto de estado.");
      else setMutationError("No se pudo asignar el propietario.");
    } finally {
      if (origin === lifecycle.current) mutationRequest.current = false;
      if (origin === lifecycle.current) setMutationPending(false);
    }
  }

  async function revokeOwner(userId: string) {
    if (mutationRequest.current) return;
    if (
      !window.confirm(
        `¿Revocar el propietario ${userId}? Se conservarán los demás roles operativos.`,
      )
    )
      return;
    const origin = lifecycle.current;
    mutationRequest.current = true;
    setMutationPending(true);
    setMutationError("");
    setSuccess("");
    try {
      await revokeClinicOwner(clinicId, userId);
      if (origin !== lifecycle.current) return;
      setSuccess("Propietario revocado correctamente.");
      await refreshOwners(origin);
    } catch (cause) {
      if (origin !== lifecycle.current) return;
      if (cause instanceof ApiError && cause.status === 403) onForbidden(generation);
      else if (cause instanceof ApiError && cause.status === 409)
        setMutationError("No se pudo revocar el propietario por un conflicto de estado.");
      else setMutationError("No se pudo revocar el propietario.");
    } finally {
      if (origin === lifecycle.current) mutationRequest.current = false;
      if (origin === lifecycle.current) setMutationPending(false);
    }
  }

  return (
    <div aria-label="Propietarios y usuarios elegibles">
      <section aria-label="Propietarios activos">
        <h4>Propietarios activos</h4>
        {ownersLoading && <p role="status">Cargando propietarios…</p>}
        {ownersError && ownersFailure && (
          <>
            <p role="alert">{ownersError}</p>
            <button type="button" onClick={() => void loadOwners(ownersFailedCursor ?? undefined)}>
              Reintentar propietarios
            </button>
          </>
        )}
        {!ownersLoading && !ownersError && owners.length === 0 && (
          <p>Esta clínica no tiene propietarios activos.</p>
        )}
        {owners.length > 0 && (
          <ul>
            {owners.map((owner) => (
              <li className="owner-row" key={owner.user_id}>
                <span className="owner-identity">
                  {owner.user_id} — {owner.status} — {owner.roles.map(roleLabel).join(", ")}
                </span>
                <button
                  type="button"
                  disabled={mutationPending}
                  onClick={() => void revokeOwner(owner.user_id)}
                >
                  Revocar propietario
                </button>
              </li>
            ))}
          </ul>
        )}
        {ownersCursor && (
          <button type="button" onClick={() => void loadOwners(ownersCursor)}>
            Siguiente página de propietarios
          </button>
        )}
        <span aria-hidden="true" />
      </section>
      {mutationError && <p role="alert">{mutationError}</p>}
      {success && <p role="status">{success}</p>}
      <section aria-label="Buscar usuarios elegibles">
        <h4>Buscar usuarios elegibles</h4>
        <input
          className="form-control"
          aria-label="Prefijo de UserId"
          value={prefix}
          onChange={(event) => setPrefix(event.target.value)}
        />
        <button type="button" onClick={submitSearch}>
          Buscar
        </button>
        {eligibleLoading && <p role="status">Buscando usuarios…</p>}
        {eligibleError && <p role="alert">{eligibleError}</p>}
        {!eligibleLoading && !eligibleError && eligible.length === 0 && searchExecuted && (
          <p>No se encontraron usuarios elegibles.</p>
        )}
        {eligibleFailure && (
          <button
            type="button"
            onClick={() => void searchEligible(eligibleFailedCursor ?? undefined)}
          >
            Reintentar búsqueda
          </button>
        )}
        {eligible.length > 0 && (
          <ul>
            {eligible.map((owner) => (
              <li className="owner-row" key={owner.user_id}>
                <span className="owner-identity">{owner.user_id}</span>
                <button
                  type="button"
                  disabled={mutationPending}
                  onClick={() => void assignOwner(owner.user_id)}
                >
                  Asignar propietario
                </button>
              </li>
            ))}
          </ul>
        )}
        {eligibleCursor && (
          <button type="button" onClick={() => void searchEligible(eligibleCursor)}>
            Siguiente página de usuarios
          </button>
        )}
        <span aria-hidden="true" />
      </section>
    </div>
  );
}

export function PlatformAdministration({
  ready,
  onPublicationChanged,
}: {
  ready: boolean;
  onPublicationChanged?: (clinic: AdminClinic) => Promise<void> | void;
}) {
  const auth = useAuth();
  const [authority, setAuthority] = useState<AuthorityState>("anonymous");
  const [clinics, setClinics] = useState<AdminClinic[]>([]);
  const [nextCursor, setNextCursor] = useState<string | null>(null);
  const [failedCursor, setFailedCursor] = useState<string | null>(null);
  const [listError, setListError] = useState(false);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState("");
  const generation = useRef(0);
  const detailRequest = useRef(0);
  const loadingRequest = useRef(false);
  const mutationRequest = useRef(false);
  const [authorizedIdentity, setAuthorizedIdentity] = useState<string>();
  const [open, setOpen] = useState(false);
  const [selected, setSelected] = useState<AdminClinic | null>(null);
  const [detailLoading, setDetailLoading] = useState(false);
  const [formOpen, setFormOpen] = useState(false);
  const [form, setForm] = useState({
    name: "",
    slug: "",
    timezone: "America/Argentina/Buenos_Aires",
    province_id: "",
    locality_id: "",
  });
  const [geographicCatalog, setGeographicCatalog] = useState<GeographicCatalog>();
  const [geographicLoading, setGeographicLoading] = useState(false);
  const [geographicError, setGeographicError] = useState("");
  const geographicRequest = useRef(0);
  const [geographicRetry, setGeographicRetry] = useState(0);
  const [mutationLoading, setMutationLoading] = useState(false);
  const [administrativeGeneration, setAdministrativeGeneration] = useState(0);

  useEffect(() => {
    const current = ++generation.current;
    setAdministrativeGeneration(current);
    setClinics([]);
    setNextCursor(null);
    setFailedCursor(null);
    setListError(false);
    setOpen(false);
    setSelected(null);
    setFormOpen(false);
    setLoading(false);
    setDetailLoading(false);
    setMutationLoading(false);
    setForm({
      name: "",
      slug: "",
      timezone: "America/Argentina/Buenos_Aires",
      province_id: "",
      locality_id: "",
    });
    setGeographicCatalog(undefined);
    setGeographicError("");
    geographicRequest.current += 1;
    setGeographicRetry(0);
    loadingRequest.current = false;
    mutationRequest.current = false;
    setError("");
    if (!ready || auth.status !== "authenticated") {
      setAuthority("anonymous");
      setAuthorizedIdentity(undefined);
      return;
    }
    setAuthority("loading");
    void getPlatformAuthority()
      .then((value) => {
        if (current !== generation.current) return;
        if (value.status === "active" && value.user_id === auth.userId) {
          setAuthorizedIdentity(value.user_id);
          setAuthority("authorized");
        } else {
          setAuthorizedIdentity(undefined);
          setAuthority("forbidden");
        }
      })
      .catch((cause: unknown) => {
        if (current !== generation.current) return;
        setAuthorizedIdentity(undefined);
        setAuthority(
          cause instanceof ApiError && cause.status === 403 ? "forbidden" : "unavailable",
        );
      });
    return () => {
      generation.current += 1;
    };
  }, [ready, auth.status, auth.userId]);

  useEffect(() => {
    if (!formOpen || geographicCatalog) return;
    const request = ++geographicRequest.current;
    setGeographicLoading(true);
    setGeographicError("");
    void loadGeographicCatalog()
      .then((catalog) => {
        if (request === geographicRequest.current) setGeographicCatalog(catalog);
      })
      .catch(() => {
        if (request === geographicRequest.current)
          setGeographicError("No se pudieron cargar las provincias y localidades.");
      })
      .finally(() => {
        if (request === geographicRequest.current) setGeographicLoading(false);
      });
    return () => {
      if (request === geographicRequest.current) {
        geographicRequest.current += 1;
        setGeographicLoading(false);
      }
    };
  }, [formOpen, geographicCatalog, geographicRetry]);

  async function loadClinics(pageCursor: string | null = null) {
    if (
      authority !== "authorized" ||
      authorizedIdentity !== auth.userId ||
      loadingRequest.current ||
      mutationRequest.current
    )
      return;
    const current = generation.current;
    loadingRequest.current = true;
    setLoading(true);
    setError("");
    setListError(false);
    try {
      const page = await listAdminClinics(50, pageCursor ?? undefined);
      if (current !== generation.current) return;
      setClinics((currentClinics) =>
        pageCursor ? [...currentClinics, ...page.items] : page.items,
      );
      setNextCursor(page.next_cursor);
      setFailedCursor(null);
      setListError(false);
    } catch (cause: unknown) {
      if (current !== generation.current) return;
      if (cause instanceof ApiError && cause.status === 403) {
        invalidateAdministrativeAccess(current);
      } else {
        setFailedCursor(pageCursor);
        setListError(true);
        setError("No se pudo cargar la administración. Podés reintentar.");
      }
    } finally {
      if (current === generation.current) {
        setLoading(false);
        loadingRequest.current = false;
      }
    }
  }

  async function showDetail(clinicId: string) {
    const request = ++detailRequest.current;
    const current = generation.current;
    setDetailLoading(true);
    setError("");
    try {
      const value = await getAdminClinic(clinicId);
      if (current === generation.current && request === detailRequest.current) setSelected(value);
    } catch (cause) {
      if (current === generation.current && request === detailRequest.current)
        if (cause instanceof ApiError && cause.status === 403)
          invalidateAdministrativeAccess(current);
        else setError("No se pudo cargar la clínica.");
    } finally {
      if (current === generation.current && request === detailRequest.current)
        setDetailLoading(false);
    }
  }

  function closeDetail() {
    detailRequest.current += 1;
    setSelected(null);
    setDetailLoading(false);
    setError("");
    setListError(false);
  }

  async function submitClinic(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (
      mutationLoading ||
      mutationRequest.current ||
      !form.name.trim() ||
      !form.slug.trim() ||
      !form.timezone.trim() ||
      !geographySelectionValid
    ) {
      setError("Completá todos los campos.");
      return;
    }
    const current = generation.current;
    mutationRequest.current = true;
    setMutationLoading(true);
    setError("");
    setListError(false);
    try {
      const created = await createAdminClinic(form);
      if (current === generation.current) {
        setClinics((items) => [...items, created]);
        setSelected(created);
        setFormOpen(false);
      }
    } catch (cause) {
      if (current !== generation.current) return;
      if (cause instanceof ApiError && cause.status === 403) {
        invalidateAdministrativeAccess(current);
      } else if (cause instanceof ApiError && cause.status === 409)
        setError("Ya existe una clínica con ese slug. Revisá el slug e intentá nuevamente.");
      else if (cause instanceof ApiError && cause.status === 400)
        setError(
          "No se pudo validar la clínica. Revisá los datos y la provincia/localidad seleccionadas.",
        );
      else setError("No se pudo crear la clínica. Revisá los datos ingresados.");
    } finally {
      if (current === generation.current) {
        setMutationLoading(false);
        mutationRequest.current = false;
      }
    }
  }

  const geographySelectionValid = (() => {
    const province = geographicCatalog?.provinces.find((item) => item.id === form.province_id);
    const locality = geographicCatalog?.localities.find((item) => item.id === form.locality_id);
    return (
      Boolean(geographicCatalog) &&
      !geographicLoading &&
      !geographicError &&
      Boolean(province) &&
      Boolean(locality) &&
      locality?.province_id === form.province_id
    );
  })();

  async function changePublication() {
    if (
      !selected ||
      mutationLoading ||
      mutationRequest.current ||
      authorizedIdentity !== auth.userId
    )
      return;
    const publish = selected.publication_status === "draft";
    const message = publish
      ? "¿Publicar clínica?"
      : "La clínica dejará de aparecer en el catálogo público y no aceptará nuevos turnos. Los turnos existentes se conservarán. ¿Continuar?";
    if (!window.confirm(message)) return;
    const current = generation.current;
    const clinicId = selected.clinic_id;
    mutationRequest.current = true;
    setMutationLoading(true);
    setError("");
    setListError(false);
    try {
      const value = publish
        ? await publishAdminClinic(selected.clinic_id)
        : await unpublishAdminClinic(selected.clinic_id);
      if (current === generation.current) {
        setSelected((currentSelected) =>
          currentSelected?.clinic_id === clinicId ? value : currentSelected,
        );
        setClinics((items) =>
          items.map((item) => (item.clinic_id === value.clinic_id ? value : item)),
        );
        void onPublicationChanged?.(value);
      }
    } catch (cause) {
      if (current !== generation.current) return;
      if (cause instanceof ApiError && cause.status === 403) {
        invalidateAdministrativeAccess(current);
      } else if (cause instanceof ApiError && cause.status === 409)
        setError(
          publish
            ? "No se pudo publicar: la clínica necesita un Owner activo y una localidad geográfica disponible."
            : "No se pudo despublicar por un conflicto de estado.",
        );
      else setError("No se pudo actualizar la publicación.");
    } finally {
      if (current === generation.current) {
        setMutationLoading(false);
        mutationRequest.current = false;
      }
    }
  }

  function invalidateAdministrativeAccess(current: number) {
    if (current !== generation.current) return;
    generation.current += 1;
    setAdministrativeGeneration(generation.current);
    setAuthority("forbidden");
    setAuthorizedIdentity(undefined);
    setClinics([]);
    setNextCursor(null);
    setFailedCursor(null);
    setListError(false);
    setSelected(null);
    setOpen(false);
    setFormOpen(false);
    setLoading(false);
    setDetailLoading(false);
    setMutationLoading(false);
    setError("");
    setForm({
      name: "",
      slug: "",
      timezone: "America/Argentina/Buenos_Aires",
      province_id: "",
      locality_id: "",
    });
    loadingRequest.current = false;
    mutationRequest.current = false;
  }

  const invalidateOwnership = useCallback((origin: number) => {
    invalidateAdministrativeAccess(origin);
  }, []);

  if (
    !ready ||
    authority !== "authorized" ||
    authorizedIdentity !== auth.userId ||
    auth.status !== "authenticated"
  )
    return null;
  return (
    <section aria-label="Administración" className="administration-panel">
      <button
        className="nav-button"
        type="button"
        onClick={() => {
          setOpen(true);
          if (!clinics.length) void loadClinics();
        }}
      >
        Administración
      </button>
      {open && (
        <div>
          <div className="admin-heading">
            <h2>Gestión de clínicas</h2>
            <span className="admin-badge">Administración</span>
          </div>
          <button
            className="primary-button"
            type="button"
            onClick={() => setFormOpen((value) => !value)}
          >
            Nueva clínica
          </button>
          <PlatformOwnerCreation />
          {formOpen && (
            <form className="clinic-form" onSubmit={submitClinic}>
              <label>
                Nombre
                <input
                  className="form-control"
                  required
                  value={form.name}
                  onChange={(event) => setForm({ ...form, name: event.target.value })}
                />
              </label>
              <label>
                Slug
                <input
                  className="form-control"
                  required
                  value={form.slug}
                  onChange={(event) => setForm({ ...form, slug: event.target.value })}
                />
              </label>
              <label>
                Zona horaria
                <input
                  className="form-control"
                  required
                  value={form.timezone}
                  onChange={(event) => setForm({ ...form, timezone: event.target.value })}
                />
              </label>
              <label>
                Provincia
                <select
                  required
                  value={form.province_id}
                  disabled={geographicLoading || !!geographicError || mutationLoading}
                  onChange={(event) =>
                    setForm({ ...form, province_id: event.target.value, locality_id: "" })
                  }
                >
                  <option value="">Seleccionar provincia</option>
                  {geographicCatalog?.provinces.map((province) => (
                    <option key={province.id} value={province.id}>
                      {province.name}
                    </option>
                  ))}
                </select>
              </label>
              <label>
                Localidad
                <select
                  required
                  value={form.locality_id}
                  disabled={
                    !form.province_id || geographicLoading || !!geographicError || mutationLoading
                  }
                  onChange={(event) => setForm({ ...form, locality_id: event.target.value })}
                >
                  <option value="">Seleccionar localidad</option>
                  {geographicCatalog?.localities
                    .filter((locality) => locality.province_id === form.province_id)
                    .map((locality) => (
                      <option key={locality.id} value={locality.id}>
                        {locality.name}
                      </option>
                    ))}
                </select>
              </label>
              {geographicLoading && <p role="status">Cargando provincias y localidades…</p>}
              {geographicError && (
                <>
                  <p role="alert">{geographicError}</p>
                  <button type="button" onClick={() => setGeographicRetry((value) => value + 1)}>
                    Reintentar ubicaciones
                  </button>
                </>
              )}
              <p className="form-hint">
                Usá una zona horaria IANA, por ejemplo <code>America/Argentina/Buenos_Aires</code>.
              </p>
              <button
                className="primary-button"
                type="submit"
                disabled={
                  mutationLoading ||
                  geographicLoading ||
                  Boolean(geographicError) ||
                  !geographicCatalog ||
                  !geographySelectionValid
                }
              >
                {mutationLoading ? "Creando…" : "Crear clínica"}
              </button>
            </form>
          )}
          {loading && <p role="status">Cargando clínicas…</p>}
          {error && (
            <>
              <p className="error-message" role="alert">
                {error}
              </p>
              {listError && (
                <button type="button" onClick={() => void loadClinics(failedCursor)}>
                  Reintentar
                </button>
              )}
            </>
          )}
          {!loading && !error && clinics.length === 0 && <p>No hay clínicas.</p>}
          {clinics.length > 0 && (
            <ul>
              {clinics.map((clinic) => (
                <li className="clinic-row" key={clinic.clinic_id}>
                  <button
                    className="clinic-row-button"
                    type="button"
                    onClick={() => void showDetail(clinic.clinic_id)}
                  >
                    <span>
                      {clinic.name}
                      <small>
                        {clinic.slug} · {clinic.timezone}
                      </small>
                    </span>
                    <span className={`publication-status ${clinic.publication_status}`}>
                      {clinic.publication_status === "draft" ? "Borrador" : "Publicada"}
                    </span>
                  </button>
                </li>
              ))}
            </ul>
          )}
          {detailLoading && <p role="status">Cargando detalle…</p>}
          {selected && (
            <article className="clinic-detail">
              <button className="secondary-button" type="button" onClick={closeDetail}>
                Volver
              </button>
              <h3>{selected.name}</h3>
              <p>
                {selected.slug} — {selected.timezone}
              </p>
              <p className={`publication-status ${selected.publication_status}`}>
                {selected.publication_status === "draft" ? "Borrador" : "Publicada"}
              </p>
              <p>{new Date(selected.created_at).toLocaleDateString("es-AR")}</p>
              <DirectoryProfileEditor
                key={`${authorizedIdentity}:${selected.clinic_id}`}
                clinicId={selected.clinic_id}
                canEdit
              />
              <ClinicOwnershipPanel
                key={`${administrativeGeneration}:${selected.clinic_id}`}
                clinicId={selected.clinic_id}
                generation={administrativeGeneration}
                onForbidden={invalidateOwnership}
              />
              <button
                className="primary-button publication-button"
                type="button"
                disabled={mutationLoading}
                onClick={() => void changePublication()}
              >
                {selected.publication_status === "draft"
                  ? "Publicar clínica"
                  : "Despublicar clínica"}
              </button>
            </article>
          )}
          {nextCursor && (
            <button type="button" onClick={() => void loadClinics(nextCursor)}>
              Siguiente página
            </button>
          )}
        </div>
      )}
    </section>
  );
}

function PlatformOwnerCreation() {
  const [username, setUsername] = useState("");
  const [email, setEmail] = useState("");
  const [firstName, setFirstName] = useState("");
  const [lastName, setLastName] = useState("");
  const [password, setPassword] = useState("");
  const [message, setMessage] = useState("");
  return (
    <form
      className="management-form"
      onSubmit={async (event) => {
        event.preventDefault();
        setMessage("");
        try {
          await createAccount({
            username,
            email,
            first_name: firstName,
            last_name: lastName,
            temporary_password: password,
            account_type: "clinic-owner",
          });
          setMessage("Clinic-owner account created.");
        } catch {
          setMessage("The account could not be created.");
        }
      }}
    >
      <h3>Create clinic-owner account</h3>
      <input
        required
        placeholder="Username"
        value={username}
        onChange={(e) => setUsername(e.target.value)}
      />
      <input
        required
        type="email"
        placeholder="Email"
        value={email}
        onChange={(e) => setEmail(e.target.value)}
      />
      <input
        required
        placeholder="First name"
        value={firstName}
        onChange={(e) => setFirstName(e.target.value)}
      />
      <input
        required
        placeholder="Last name"
        value={lastName}
        onChange={(e) => setLastName(e.target.value)}
      />
      <input
        required
        minLength={8}
        type="password"
        placeholder="Temporary password"
        value={password}
        onChange={(e) => setPassword(e.target.value)}
      />
      <button type="submit">Create account</button>
      {message && <p role="status">{message}</p>}
    </form>
  );
}
