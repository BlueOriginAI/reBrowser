diff --git a/chrome/browser/ui/webui/settings/remocode_account_handler.cc b/chrome/browser/ui/webui/settings/remocode_account_handler.cc
new file mode 100644
--- /dev/null
+++ b/chrome/browser/ui/webui/settings/remocode_account_handler.cc
@@ -0,0 +1,194 @@
+// Copyright 2026 The Chromium Authors
+// Use of this source code is governed by a BSD-style license.
+#include "chrome/browser/ui/webui/settings/remocode_account_handler.h"
+#include "base/functional/bind.h"
+#include "base/supports_user_data.h"
+#include "base/task/single_thread_task_runner.h"
+#include "net/base/url_util.h"
+#include "content/public/browser/web_contents.h"
+#include "chrome/browser/browseros/account/remocode_account_service.h"
+#include "chrome/browser/browseros/account/remocode_account_service_factory.h"
+#include "chrome/browser/profiles/profile.h"
+#include "chrome/browser/profiles/profiles_state.h"
+#include "chrome/browser/ui/profiles/profile_picker.h"
+#include "chrome/browser/ui/browser_window/public/browser_window_interface.h"
+#include "chrome/browser/ui/browser_window/public/global_browser_collection.h"
+#include "chrome/browser/ui/navigator/browser_navigator.h"
+#include "chrome/browser/ui/navigator/browser_navigator_params.h"
+#include "content/public/browser/web_ui.h"
+#include "ui/base/page_transition_types.h"
+#include "ui/base/window_open_disposition.h"
+#include "ui/base/webui/web_ui_util.h"
+
+namespace settings {
+namespace {
+bool CanAddProfile(Profile* profile) {
+  return profile && profile->IsRegularProfile() &&
+         !profile->IsOffTheRecord() && !profile->IsGuestSession() &&
+         profiles::IsProfileCreationAllowed();
+}
+void OpenAccountURL(Profile* profile, const GURL& url) {
+  NavigateParams params(profile, url, ui::PAGE_TRANSITION_LINK);
+  params.disposition = WindowOpenDisposition::NEW_FOREGROUND_TAB;
+  Navigate(&params);
+}
+class LoginTabSession final : public base::SupportsUserData::Data {
+ public:
+  LoginTabSession(remocode::AccountService* service, content::WebContents* contents)
+      : service_(service->GetWeakPtr()), contents_(contents->GetWeakPtr()),
+        subscription_(service->Observe(base::BindRepeating(
+            &LoginTabSession::OnStateChanged, base::Unretained(this)))) {}
+  ~LoginTabSession() override {
+    subscription_ = {};
+    if (service_) service_->CancelWaitingForCallback();
+  }
+ private:
+  void OnStateChanged() {
+    if (!service_) return;
+    const auto state = service_->GetState();
+    const auto* phase = state.FindString("state");
+    if (phase && *phase == "authorizing") return;
+    service_.reset();
+    subscription_ = {};
+    base::SingleThreadTaskRunner::GetCurrentDefault()->PostTask(
+        FROM_HERE, base::BindOnce(&content::WebContents::Close, contents_));
+  }
+  base::WeakPtr<remocode::AccountService> service_;
+  base::WeakPtr<content::WebContents> contents_;
+  base::CallbackListSubscription subscription_;
+};
+
+void OpenLoginTab(base::WeakPtr<remocode::AccountService> service,
+                  base::WeakPtr<BrowserWindowInterface> browser,
+                  const GURL& authorization) {
+  if (!service) return;
+  if (!browser) {
+    service->Cancel();
+    return;
+  }
+
+  // The broker URL has already passed the native OAuth/PKCE checks. The
+  // website validates the consent destination before continuing the flow.
+  GURL::Replacements query;
+  query.SetQueryStr(authorization.query());
+  const GURL consent = GURL("https://remocode.cc/oauth-consent")
+                           .ReplaceComponents(query);
+  const GURL login = net::AppendQueryParameter(
+      GURL("https://remocode.cc/?auth=sign-in"), "redirect_url", consent.spec());
+  NavigateParams params(browser.get(), login, ui::PAGE_TRANSITION_LINK);
+  params.disposition = WindowOpenDisposition::NEW_FOREGROUND_TAB;
+  params.tabstrip_add_types |= AddTabTypes::ADD_INHERIT_OPENER;
+  Navigate(&params);
+  auto* tab = params.navigated_or_inserted_contents.get();
+  if (!tab) {
+    service->Cancel();
+    return;
+  }
+  static constexpr char kSessionKey = 0;
+  tab->SetUserData(&kSessionKey, std::make_unique<LoginTabSession>(service.get(), tab));
+}
+}  // namespace
+
+void StartRemocodeLogin(BrowserWindowInterface* browser) {
+  if (!browser) return;
+  auto* service = remocode::AccountServiceFactory::GetForProfile(browser->GetProfile());
+  if (service) {
+    service->Login(base::BindOnce(&OpenLoginTab, service->GetWeakPtr(),
+                                  browser->GetWeakPtr()));
+  }
+}
+RemocodeAccountHandler::RemocodeAccountHandler() = default;
+RemocodeAccountHandler::~RemocodeAccountHandler() = default;
+void RemocodeAccountHandler::RegisterMessages() {
+  web_ui()->RegisterMessageCallback("remocodeAccountGetState",
+      base::BindRepeating(&RemocodeAccountHandler::HandleGetState,
+                          base::Unretained(this)));
+  web_ui()->RegisterMessageCallback("remocodeAccountAddProfile",
+      base::BindRepeating(&RemocodeAccountHandler::HandleAddProfile,
+                          base::Unretained(this)));
+  const std::pair<const char*, Command> commands[] = {
+      {"remocodeAccountLogin", Command::kLogin},
+      {"remocodeAccountCancel", Command::kCancel},
+      {"remocodeAccountLogout", Command::kLogout},
+      {"remocodeAccountManage", Command::kManage},
+      {"remocodeAccountRetry", Command::kRetry}};
+  for (const auto& [name, command] : commands) {
+    web_ui()->RegisterMessageCallback(name,
+        base::BindRepeating(&RemocodeAccountHandler::HandleCommand,
+                            base::Unretained(this), command));
+  }
+}
+remocode::AccountService* RemocodeAccountHandler::GetService() {
+  return remocode::AccountServiceFactory::GetForProfile(
+      Profile::FromWebUI(web_ui()));
+}
+base::DictValue RemocodeAccountHandler::GetState() {
+  if (auto* service = GetService()) {
+    auto state = service->GetState();
+    state.Set("canAddProfile", CanAddProfile(Profile::FromWebUI(web_ui())));
+    if (state.FindString("state") && *state.FindString("state") == "signedIn" &&
+        !service->GetAvatarImage().isNull()) {
+      state.Set("avatarDataUrl", webui::GetBitmapDataUrl(
+          *service->GetAvatarImage().bitmap()));
+    }
+    return state;
+  }
+  base::DictValue result;
+  result.Set("canAddProfile", CanAddProfile(Profile::FromWebUI(web_ui())));
+  result.Set("state", "error");
+  result.Set("message", "profileUnavailable");
+  result.Set("busy", false);
+  result.Set("displayName", "");
+  result.Set("email", "");
+  return result;
+}
+void RemocodeAccountHandler::HandleGetState(const base::ListValue& args) {
+  if (args.size() != 1 || !args[0].is_string()) return;
+  AllowJavascript();
+  ResolveJavascriptCallback(args[0], GetState());
+}
+void RemocodeAccountHandler::HandleAddProfile(const base::ListValue& args) {
+  // No caller-supplied profile path or URL. Match the native profile menu's
+  // policy and open its existing creation flow without copying account data.
+  if (!args.empty() || !CanAddProfile(Profile::FromWebUI(web_ui()))) return;
+  ProfilePicker::Show(ProfilePicker::Params::FromEntryPoint(
+      ProfilePicker::EntryPoint::kProfileMenuAddNewProfile));
+}
+void RemocodeAccountHandler::HandleCommand(
+    Command command, const base::ListValue& args) {
+  AllowJavascript();
+  if (!args.empty()) { OnStateChanged(); return; }
+  auto* service = GetService();
+  if (!service) { OnStateChanged(); return; }
+  switch (command) {
+    case Command::kLogin: {
+      auto* browser = GlobalBrowserCollection::GetInstance()->FindBrowserWithTab(
+          web_ui()->GetWebContents());
+      StartRemocodeLogin(browser);
+      break;
+    }
+    case Command::kCancel: service->Cancel(); break;
+    case Command::kLogout: service->Logout(); break;
+    case Command::kRetry: service->Retry(); break;
+    case Command::kManage:
+      OpenAccountURL(Profile::FromWebUI(web_ui()), GURL("https://remocode.cc/me"));
+      break;
+  }
+  // Acknowledge even no-op commands, so UI pending state is never stuck.
+  OnStateChanged();
+}
+void RemocodeAccountHandler::OnStateChanged() {
+  if (IsJavascriptAllowed()) {
+    FireWebUIListener("remocode-account-changed", GetState());
+  }
+}
+void RemocodeAccountHandler::OnJavascriptAllowed() {
+  if (auto* service = GetService()) {
+    subscription_ = service->Observe(base::BindRepeating(
+        &RemocodeAccountHandler::OnStateChanged, base::Unretained(this)));
+  }
+}
+void RemocodeAccountHandler::OnJavascriptDisallowed() {
+  subscription_ = {};
+}
+}  // namespace settings
