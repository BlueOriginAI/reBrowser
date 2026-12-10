diff --git a/chrome/browser/ui/extensions/extensions_toolbar_view_model.cc b/chrome/browser/ui/extensions/extensions_toolbar_view_model.cc
index 2ec1cf51cd..27aa2bb9c9 100644
--- a/chrome/browser/ui/extensions/extensions_toolbar_view_model.cc
+++ b/chrome/browser/ui/extensions/extensions_toolbar_view_model.cc
@@ -579,7 +579,18 @@ void ExtensionsToolbarViewModel::OnShowAccessRequestsInToolbarChanged(
 void ExtensionsToolbarViewModel::OnToolbarActionsModelShutdown() {
   actions_model_observation_.Reset();
   actions_model_ = nullptr;
-  actions_.clear();
+
+  // Do not clear `actions_` here. The platform views (`ToolbarActionView` on
+  // desktop, `WebUIToolbarExtensionsContainer` entries) hold raw pointers to
+  // these models and are only destroyed later, together with the BrowserWidget.
+  // During profile shutdown the profile's keyed services are torn down before
+  // BrowserManagerService destroys its Browsers, so clearing the models here
+  // leaves those views with dangling `view_model_` pointers. They then crash
+  // in ToolbarActionView::RemovedFromWidget() (and the view destructor) when
+  // the widget removes its child views.
+  // `actions_` is destroyed together with this view model, which happens after
+  // the owning views have removed their action views (see
+  // ExtensionsToolbarDesktop::~ExtensionsToolbarDesktop()).
 }
 
 void ExtensionsToolbarViewModel::OnPermissionsManagerShutdown() {
