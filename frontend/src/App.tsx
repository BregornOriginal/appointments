import { BrowserRouter, Route, Routes } from "react-router";
import { Layout } from "./components/Layout";
import { AuthProvider } from "./context/AuthContext";
import { AcceptInvitationPage } from "./pages/AcceptInvitationPage";
import { AccountSecurityPage } from "./pages/AccountSecurityPage";
import { AdminPortalPage } from "./pages/AdminPortalPage";
import { HomePage } from "./pages/HomePage";
import { InstitutionalPortalPage } from "./pages/InstitutionalPortalPage";
import { LoginPage } from "./pages/LoginPage";
import { ForgotPasswordPage, ResetPasswordPage } from "./pages/PasswordRecoveryPages";
import { PatientPortalPage } from "./pages/PatientPortalPage";
import { PublicClinicDetailPage } from "./pages/PublicClinicDetailPage";
import { RegisterPage } from "./pages/RegisterPage";
import { VerifyEmailPage } from "./pages/VerifyEmailPage";

export function AppRoutes() {
  return (
    <AuthProvider>
      <Layout>
        <Routes>
          <Route path="/" element={<HomePage />} />
          <Route path="/clinicas/:slug" element={<PublicClinicDetailPage />} />
          <Route path="/ingresar" element={<LoginPage />} />
          <Route path="/registro" element={<RegisterPage />} />
          <Route path="/verificar-email" element={<VerifyEmailPage />} />
          <Route path="/recuperar-contrasena" element={<ForgotPasswordPage />} />
          <Route path="/restablecer-contrasena" element={<ResetPasswordPage />} />
          <Route path="/invitaciones/aceptar" element={<AcceptInvitationPage />} />
          <Route path="/paciente" element={<PatientPortalPage />} />
          <Route path="/institucional" element={<InstitutionalPortalPage />} />
          <Route path="/admin" element={<AdminPortalPage />} />
          <Route path="/cuenta" element={<AccountSecurityPage />} />
        </Routes>
      </Layout>
    </AuthProvider>
  );
}

export function App() {
  return (
    <BrowserRouter>
      <AppRoutes />
    </BrowserRouter>
  );
}
