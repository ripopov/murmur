# MatterLeast a6ca36e7

See the [official Mattermost checklists](docs/parity/README.md) for additional mandatory scenarios. Use the pinned clients together with this baseline.


D = Linux and Windows. A = archived Android scope. Only the desktop portion of D+A rows is active. Default prerequisite is standard Mattermost where networked. Test names index reference contracts, never Murmur evidence. Later upstream changes excluded. Roadmap.md unchecked plans are roadmap items. Calls and plugin cases are deferred under [current scope exceptions](goal.md#current-scope-exceptions). Platform and capability assignments preliminary.

Behavior | Reference | Platform | Requires | Status | Evidence
---|---|---|---|---|---
statusesUpdateRolesWithoutRecreatingRows | tests/AccountListModelTest.cpp | D+A | base | open | —
reorderAndRemoveDoNotResetModels | tests/AccountListModelTest.cpp | D+A | base | open | —
preservesBackgroundAttentionAndAggregatesAcrossAccounts | tests/AccountTrayBadgeModelTest.cpp | D+A | base | partial | [System tray](docs/checks/tray.md), scripts/check-tray
saturatesInsteadOfOverflowingAndDropsOnlyRemovedAccount | tests/AccountTrayBadgeModelTest.cpp | D+A | base | partial | [System tray](docs/checks/tray.md), scripts/check-tray
accountAliasesAndViewOrderUpdateIncrementally | tests/AccountWorkspaceEditTest.cpp | D+A | base | partial | [Workspace editor](docs/checks/workspaces.md)
removingServerFromViewDiscardsOnlyItsNavigation | tests/AccountWorkspaceEditTest.cpp | D+A | base | pass | core/src/workspaces/tests.rs and core/src/storage/views.rs
verifiedRemoteAccountIdentityCannotBeEditedFromLayout | tests/AccountWorkspaceEditTest.cpp | D+A | base | pass | core/src/workspaces/tests.rs and core/src/storage/views.rs
invalidViewMembershipDoesNotChangeCatalog | tests/AccountWorkspaceEditTest.cpp | D+A | base | pass | core/src/workspaces/tests.rs and core/src/storage/views.rs
layoutEditorShowsAllAccountsAndEditsMembershipInOneDialog | tests/AccountWorkspaceEditTest.cpp | D+A | base | partial | [Workspace editor](docs/checks/workspaces.md)
inlineServerActionsHandleClicksWithoutOpeningServer | tests/AccountWorkspaceEditTest.cpp | D+A | base | open | —
serversPageUsesSharedTreeAndProvidesLayoutControls | tests/AccountWorkspaceEditTest.cpp | D+A | base | partial | [Workspace editor](docs/checks/workspaces.md)
initializeAndStreamMultipleTurns | tests/AcpClientTest.cpp | D+A | base | open | —
permissionsAreExplicitAndStructured | tests/AcpClientTest.cpp | D+A | base | open | —
cancelAndDenyUndeclaredClientMethods | tests/AcpClientTest.cpp | D+A | base | open | —
resumesWithTheSameMcpConfiguration | tests/AcpClientTest.cpp | D+A | base | open | —
refusesUnusableLaunchConfiguration | tests/AcpClientTest.cpp | D+A | base | open | —
aiMcpServerIsScopedToItsBackend | tests/AiCompileTimeGateTest.cpp | D+A | base | open | —
aiSettingsMatchBuildFlag | tests/AiCompileTimeGateTest.cpp | D+A | base | open | —
appearancePaletteRoundTrip | tests/ApplicationFontTest.cpp | D+A | base | partial | core/src/appearance/tests.rs catalog, mappings and color contrast, [custom palettes](docs/checks/appearance.md#custom-palettes), scripts/check-palettes
applicationSettingsPageOrderAndAppearanceTabs | tests/ApplicationFontTest.cpp | D+A | base | open | —
customSchemesRefreshExistingComboBoxes | tests/ApplicationFontTest.cpp | D+A | base | partial | core/src/appearance/tests.rs catalog, mappings and color contrast, [custom palettes](docs/checks/appearance.md#custom-palettes), scripts/check-palettes
restoresSavedSizeAndUpdatesExistingAndNewWidgets | tests/ApplicationFontTest.cpp | D+A | base | partial | [Text and message layout](docs/checks/appearance.md#text-and-message-layout), scripts/check-typography
genericRowsKeepFontStateAndRestorePreview | tests/ApplicationFontTest.cpp | D+A | base | partial | [Text and message layout](docs/checks/appearance.md#text-and-message-layout), scripts/check-typography
systemPaletteMappingsAreIndependentPreviewSettings | tests/ApplicationFontTest.cpp | D+A | base | partial | core/src/appearance/tests.rs catalog, mappings and color contrast, [appearance](docs/checks/appearance.md), scripts/check-appearance
describedControlsHaveCompactHelpAndAlignedFields | tests/ApplicationFontTest.cpp | D+A | base | open | —
inlineSettingsLayoutSettlesAfterChangingValue | tests/ApplicationFontTest.cpp | D+A | base | open | —
soundVolumeUsesSliderWithLivePercentage | tests/ApplicationFontTest.cpp | D+A | base | pass | [Sound tests](docs/checks/notifications.md#event-sounds)
cacheSectionsShareEditorGeometry | tests/ApplicationFontTest.cpp | D+A | base | open | —
fontGroupsUseIndependentColumnsAndStretch | tests/ApplicationFontTest.cpp | D+A | base | partial | [Text and message layout](docs/checks/appearance.md#text-and-message-layout), scripts/check-typography
importedSizesOutsideNormalRangeRemainEditable | tests/ApplicationFontTest.cpp | D+A | base | partial | [Text and message layout](docs/checks/appearance.md#text-and-message-layout), scripts/check-typography
forcedModesApplyActualPaletteAndRestoreNative | tests/ApplicationFontTest.cpp | D+A | base | partial | [appearance](docs/checks/appearance.md), scripts/check-appearance
runtimeOwnsServicesAndPreservesPluginLookup | tests/ApplicationStartupTest.cpp | D+A | base | open | Plugin lookup deferred. Service ownership still required.
activityUsesOnlyObservedInputOrNativeIdle | tests/ApplicationStartupTest.cpp | D+A | base | partial | [Typing](docs/checks/signals.md), profile load independent of expiry, [X11 and Wayland evidence](docs/checks/signals.md#desktop-activity-sources)
invalidCatalogPreserved | tests/ApplicationStartupTest.cpp | D+A | base | pass | workspaces::tests::invalid_write_and_unreadable_ciphertext_preserve_the_original_file
emptyCatalogPresentedBeforeMigration | tests/ApplicationStartupTest.cpp | D+A | base | partial | src/accounts/spaces.rs and scripts/check-login
unsupportedVersionDoesNotRestore | tests/ApplicationStartupTest.cpp | D+A | base | partial | workspaces::tests::rejects_future_versions_extra_identity_fields_and_invalid_or_duplicate_views, src/accounts/spaces.rs, accounts::tests::versioned_identity_and_migration
incompleteLegacyCredentialsRemainAvailable | tests/ApplicationStartupTest.cpp | D+A | base | pass | core/src/accounts.rs versioned_identity_and_migration and isolated local_conversation
existingCatalogWithoutCredentialsRemainsUsable | tests/ApplicationStartupTest.cpp | D+A | base | partial | workspaces::tests::incomplete_vault_reads_never_erase_membership_or_aliases, src/accounts/spaces.rs
unavailableWebSocketRefreshesClosedChannelCountersWithoutHistory | tests/ApplicationStartupTest.cpp | D+A | base | partial | [Polling](docs/checks/transport.md#http-fallback), core/src/fallback/tests.rs, scripts/check-network
concurrentlyAuthenticatesTwoIndependentBackends | tests/ApplicationStartupTest.cpp | D+A | base | partial | scripts/check-workspaces, scripts/check-links, transport::tests
retainedPostLeaseDoesNotAffectReplacementWithSameId | tests/ApplicationStartupTest.cpp | D+A | base | open | —
eventGapRefreshesCatalogWithoutReplacingSession | tests/ApplicationStartupTest.cpp | D+A | base | partial | scripts/measure-session replayed offline marker, local Preview
explicitDisconnectSuspendsSessionWithoutLogoutOrAutoReconnect | tests/ApplicationStartupTest.cpp | D+A | base | partial | [Server management](docs/checks/signin.md#disconnect-and-change-servers), scripts/check-servers
preventsPathTraversalAndWindowsDeviceNames | tests/AttachmentSavePathsTest.cpp | D+A | base | pass | core/src/files.rs sanitize matches AttachmentSavePathsTest and covers directional overrides
managedDownloadsSurviveRestartAndNeverGuessIdentity | tests/AttachmentSavePathsTest.cpp | D+A | base | partial | [Managed downloads](docs/checks/downloads.md), core/src/downloads/tests.rs
interruptedStagingRecoveryIsJournalScoped | tests/AttachmentSavePathsTest.cpp | D+A | base | partial | [Managed downloads](docs/checks/downloads.md), core/src/downloads/tests.rs
providerReferencesAreScopedAndCountedWithoutFakePaths_data | tests/AttachmentSavePathsTest.cpp | D+A | base | open | —
providerReferencesAreScopedAndCountedWithoutFakePaths | tests/AttachmentSavePathsTest.cpp | D+A | base | open | —
duplicateNamesNeverOverwrite | tests/AttachmentSavePathsTest.cpp | D+A | base | partial | [Transfers](docs/checks/files.md), scripts/check-transfers and scripts/check-download, [Managed downloads](docs/checks/downloads.md), scripts/check-managed
recycledRowReleasesItsPostId | tests/AttentionFlashLifetimeTest.cpp | D+A | base | open | —
completedAnimationDisconnectsOldRow | tests/AttentionFlashLifetimeTest.cpp | D+A | base | open | —
contextDiesBeforeBaseClassDestroysRows | tests/AttentionFlashLifetimeTest.cpp | D+A | base | open | —
oldSourceCannotAcknowledgeNewTimeline | tests/AttentionFlashLifetimeTest.cpp | D+A | base | open | —
cachedPixmapUsesEncodedContentIdentity | tests/AvatarImageTest.cpp | D+A | base | open | —
decodeKeepsSourceResolution | tests/AvatarImageTest.cpp | D+A | base | open | —
ephemeralProtocolEventIsIndependentOfPresentation | tests/BackendMultiServerLoginTest.cpp | D+A | base | open | —
typingResolvesUnknownProfilesWithoutRevivingActivity | tests/BackendMultiServerLoginTest.cpp | D+A | base | partial | [Typing](docs/checks/signals.md), profile load independent of expiry
nativeReadReceipts | tests/BackendMultiServerLoginTest.cpp | D+A | receipt plugins | deferred | MatterLeast docs/following-attention-read-tracking.md, plugin exception
attachmentLimitsAreAccountScopedAndCheckedBeforeUpload | tests/BackendMultiServerLoginTest.cpp | D+A | base | partial | files::tests::account_limits, round_trip, [Attachment checks](docs/checks/files.md), files::intake, storage::tests::encrypted_capture_survives_draft_restart_and_pending_retry
draftSyncRecoversMissingLocalTextAfterMissedFlush | tests/BackendMultiServerLoginTest.cpp | D+A | base | pass | core/src/drafts.rs missing_text_draft_recovers_only_after_a_successful_list
editingPostPreservesOldFilesAndResolvesOnlyNewInlineFiles | tests/BackendMultiServerLoginTest.cpp | D+A | base | partial | core/src/files.rs round_trip, core/src/revise.rs
nativeRemindersAndScheduledPosts | tests/BackendMultiServerLoginTest.cpp | D+A | base | partial | [priority and reminders](docs/checks/composer.md), core/src/attention.rs, core/src/scheduled.rs synthetic server workflow tests, real license pending, [GPUI scheduling](docs/checks/composer.md), scripts/check-scheduled
postTimePresets | tests/BackendMultiServerLoginTest.cpp | D+A | base | open | —
serverDialogsRetainActionContextAndRequireBothEvents | tests/BackendMultiServerLoginTest.cpp | D+A | base | partial | docs/checks/integration.md, scripts/check-dialog, core/src/dialog/tests.rs
scopedDialogsPreserveOpaqueOriginInBothArrivalOrders | tests/BackendMultiServerLoginTest.cpp | D+A | base | partial | docs/checks/integration.md, scripts/check-dialog, core/src/dialog/tests.rs
lateRejectedCategoryMoveDoesNotRollBackNewerAcceptedOrder | tests/BackendMultiServerLoginTest.cpp | D+A | base | open | —
channelRelativeMoveConfirmsAndRollsBack | tests/BackendMultiServerLoginTest.cpp | D+A | base | open | —
preferencesCoalesceReadsAndDiscardStaleSnapshots | tests/BackendMultiServerLoginTest.cpp | D+A | base | open | —
bookmarksUseServerPreferencesAndRecoverFailedWrites | tests/BackendMultiServerLoginTest.cpp | D+A | base | open | —
directVisibilityUsesNormalizedPeerAndConfirmedPreference | tests/BackendMultiServerLoginTest.cpp | D+A | base | pass | direct::tests, [direct conversation preferences](docs/checks/sidebar.md), scripts/check-direct
sharedUserGroupModelOwnsStagedEditing | tests/BackendMultiServerLoginTest.cpp | D+A | base | open | —
groupEditRetriesOnlyUnconfirmedMembershipChanges | tests/BackendMultiServerLoginTest.cpp | D+A | base | open | —
groupMemberDirectoryRejectsIncompleteMembership | tests/BackendMultiServerLoginTest.cpp | D+A | base | open | —
joinableTeamsPaginateAndReportIncompleteDirectory | tests/BackendMultiServerLoginTest.cpp | D+A | base | partial | docs/checks/teams.md, scripts/check-teams, core/src/teams/tests.rs
teamRemovalReportsServerResultWithoutErasingCatalog | tests/BackendMultiServerLoginTest.cpp | D+A | base | open | —
postActionFailureDoesNotAdmitServerDialog | tests/BackendMultiServerLoginTest.cpp | D+A | base | partial | docs/checks/integration.md, scripts/check-dialog, core/src/dialog/tests.rs
sharedDialogValidationRejectsInvalidAndDuplicateFields | tests/BackendMultiServerLoginTest.cpp | D+A | base | partial | docs/checks/integration.md, scripts/check-dialog, core/src/dialog/tests.rs
sharedDialogRetainsFormUntilConfirmedAndFencesStaleTokens | tests/BackendMultiServerLoginTest.cpp | D+A | base | partial | docs/checks/integration.md, scripts/check-dialog, core/src/dialog/tests.rs
dialogDefaultsRetainZeroAndUnsetRadio | tests/BackendMultiServerLoginTest.cpp | D+A | base | partial | docs/checks/integration.md, scripts/check-dialog, core/src/dialog/tests.rs
networkHintsDoNotBypassWebSocketBackoffRepeatedly | tests/BackendMultiServerLoginTest.cpp | D+A | base | pass | live::retry::tests::only_a_verified_connection_resets_backoff_and_hints_are_throttled, scripts/check-network
savedTokenVerificationClassifiesGatewayAndServerOutages | tests/BackendMultiServerLoginTest.cpp | D+A | base | pass | [Recovery](docs/checks/signin.md#expired-sessions-and-recovery), auth::tests::temporary_outages_and_gateways_keep_saved_verification_pending, scripts/check-restore and scripts/check-session
agentSessionOwnsAndRevokesThreadCapability | tests/BackendMultiServerLoginTest.cpp | D+A | base | open | —
reconnectReusesCanonicalStorageAndRefreshesCatalog | tests/BackendMultiServerLoginTest.cpp | D+A | base | partial | [Server management](docs/checks/signin.md#disconnect-and-change-servers), scripts/check-servers, scripts/check-network
userPageCompletionIsIndependentAcrossTwoServers | tests/BackendMultiServerLoginTest.cpp | D+A | base | open | —
avatarsUseAccountDiskCacheWithoutCrossSessionReuse | tests/BackendMultiServerLoginTest.cpp | D+A | base | pass | transport::tests::assets, [private media cache](docs/checks/transport.md#private-media-cache)
twoUsersOnSameServerHaveSeparateBackendIdentities | tests/BackendMultiServerLoginTest.cpp | D+A | base | partial | accounts::tests::versioned_identity_and_migration, scripts/check-workspaces and scripts/check-links
accountFacadeClassifiesTemporaryLoginFailure | tests/BackendMultiServerLoginTest.cpp | D+A | base | partial | [Recovery](docs/checks/signin.md), scripts/check-session, scripts/check-restore
accountFacadeRegistersBeforeLogin | tests/BackendMultiServerLoginTest.cpp | D+A | base | open | —
candidateAccountsOwnBackendsThroughQObjectParentage | tests/BackendMultiServerLoginTest.cpp | D+A | base | open | —
perViewNavigationStateSurvivesProfileSelection | tests/BackendMultiServerLoginTest.cpp | D+A | base | partial | scripts/check-workspaces and core/src/storage/views.rs
profileTransitionsKeepSharedAccountAndWaitForWidgetsTeardown | tests/BackendMultiServerLoginTest.cpp | D+A | base | open | —
incomingProfileWaitsForEveryOutgoingBackend_data | tests/BackendMultiServerLoginTest.cpp | D+A | base | open | —
incomingProfileWaitsForEveryOutgoingBackend | tests/BackendMultiServerLoginTest.cpp | D+A | base | open | —
profileSwitchWaitsForAnAlreadyRequestedLogout_data | tests/BackendMultiServerLoginTest.cpp | D+A | base | open | —
profileSwitchWaitsForAnAlreadyRequestedLogout | tests/BackendMultiServerLoginTest.cpp | D+A | base | open | —
activeProfileRestoresHiddenAccountsButNotOtherProfiles | tests/BackendMultiServerLoginTest.cpp | D+A | base | partial | workspaces::tests::profiles_change_connections_and_views_preserve_sessions and scripts/check-workspaces
accountEditPreservesIdentityWithoutCreatingBackend | tests/BackendMultiServerLoginTest.cpp | D+A | base | partial | [Server management](docs/checks/signin.md#disconnect-and-change-servers), scripts/check-servers, core/src/accounts/binding.rs
duplicateSessionRegistrationCannotReplaceAnExistingAccount | tests/BackendMultiServerLoginTest.cpp | D+A | base | partial | [Recovery](docs/checks/signin.md), scripts/check-session, scripts/check-restore
savedAttachmentPathsDoNotSurviveAccountSwitch | tests/BackendMultiServerLoginTest.cpp | D+A | base | partial | [Transfers](docs/checks/files.md), scripts/check-transfers and scripts/check-download, [Managed downloads](docs/checks/downloads.md), scripts/check-managed
unauthorizedEndpointValidatesOnlyItsOwnAccount | tests/BackendMultiServerLoginTest.cpp | D+A | base | pass | transport::tests::anonymous_requests_cannot_poison_redirect_auth_and_only_own_401s_request_validation
cancellationOfOneLoginDoesNotCancelTheOther | tests/BackendMultiServerLoginTest.cpp | D+A | base | partial | scripts/check-restore, scripts/check-workspaces, transport::tests::resetting_a_pool_reissues_its_get_but_never_a_mutation_or_another_accounts_read
sidebarWidthSurvivesPermanentWindowRestartAndHiddenShutdown | tests/BackendMultiServerLoginTest.cpp | D+A | base | open | —
navigationControllerStopsObservingAreasBeforeWindowDestruction | tests/BackendMultiServerLoginTest.cpp | D+A | base | open | —
delayedWebSocketReplyAlreadyCountedByRestSnapshot | tests/BackendThreadSummaryTest.cpp | D+A | base | open | —
reorderedWebSocketEventsAfterSnapshotAreEachCounted | tests/BackendThreadSummaryTest.cpp | D+A | base | open | —
refreshedServerSnapshotResetsReplyBoundary | tests/BackendThreadSummaryTest.cpp | D+A | base | open | —
ownedBodySurvivesChannelDestruction | tests/BackendThreadSummaryTest.cpp | D+A | base | open | —
retainedBodyDoesNotOwnAuthor | tests/BackendThreadSummaryTest.cpp | D+A | base | open | —
rootBodyCanBeEvictedWhileReplyRemainsResident | tests/BackendThreadSummaryTest.cpp | D+A | base | open | —
missingSnapshotBoundaryKeepsConservativeLocalCounting | tests/BackendThreadSummaryTest.cpp | D+A | base | open | —
parsesPictureVersion | tests/BackendUserTest.cpp | D+A | base | open | —
profileUpdateChangesPictureVersionButNotLoadedAvatarVersion | tests/BackendUserTest.cpp | D+A | base | partial | [Profile checks](docs/checks/profiles.md)
parsesStringAndBooleanNotificationFlags | tests/BackendUserTest.cpp | D+A | base | open | —
recentMentionsUseQuotedPersonalMentionKeys | tests/BackendUserTest.cpp | D+A | base | pass | core/src/collections.rs personal_keys_follow_profile_and_exclude_broadcasts
terminalPresentationDoesNotReserveCall | tests/CallsMessagePackTest.cpp | D+A | base | deferred | Scope decision, 2026-12-17
delayedEndDoesNotCancelReplacement | tests/CallsMessagePackTest.cpp | D+A | base | deferred | Scope decision, 2026-12-17
invitationDeclineRoutes | tests/CallsMessagePackTest.cpp | D+A | base | deferred | Scope decision, 2026-12-17
encodesRealCallsBinarySdp | tests/CallsMessagePackTest.cpp | D+A | base | deferred | Scope decision, 2026-12-17
rejectsInvalidDescriptions | tests/CallsMessagePackTest.cpp | D+A | base | deferred | Scope decision, 2026-12-17
deletedEventChecksOnlyRelevantUnreadMessages | tests/ChannelActivityTrackerTest.cpp | D+A | base | open | —
deletedUnreadReconciliationNeedsCompleteServerProof | tests/ChannelActivityTrackerTest.cpp | D+A | base | open | —
unreadBadgeCountsRespectCrtAndOwnPostCredits | tests/ChannelActivityTrackerTest.cpp | D+A | base | open | —
ordinaryCountsSeedUnreadWhenCrtIsOff | tests/ChannelActivityTrackerTest.cpp | D+A | base | open | —
rootCountsSeedUnreadWhenCrtIsOn | tests/ChannelActivityTrackerTest.cpp | D+A | base | open | —
rootFieldsDoNotChangeUnreadSemanticsWhenCrtIsOff | tests/ChannelActivityTrackerTest.cpp | D+A | base | open | —
crtRootUnreadModeRequiresBothRootCounters | tests/ChannelActivityTrackerTest.cpp | D+A | base | open | —
crtFallbackReclassifiesReplyRuntimeActivity | tests/ChannelActivityTrackerTest.cpp | D+A | base | open | —
crtUsesRootMentionCount | tests/ChannelActivityTrackerTest.cpp | D+A | base | open | —
membershipResponsePreservesRuntimeActivity | tests/ChannelActivityTrackerTest.cpp | D+A | base | open | —
freshActivitySnapshotAcknowledgesOnlyCoveredRuntimeEvents | tests/ChannelActivityTrackerTest.cpp | D+A | base | open | —
serverCursorDoesNotAdvanceOnOptimisticLocalRead | tests/ChannelActivityTrackerTest.cpp | D+A | base | open | —
replacementMembershipCanRewindOldReadCursor | tests/ChannelActivityTrackerTest.cpp | D+A | base | open | —
newSessionReadWinsOverItsFirstSnapshot | tests/ChannelActivityTrackerTest.cpp | D+A | base | open | —
staleMembershipCannotRegressReadState | tests/ChannelActivityTrackerTest.cpp | D+A | base | open | —
staleMembershipCountsAreRejectedAtEqualWatermark | tests/ChannelActivityTrackerTest.cpp | D+A | base | open | —
viewingChannelClearsServerAndRuntimeUnread | tests/ChannelActivityTrackerTest.cpp | D+A | base | partial | [Read checks](docs/checks/read.md)
reopeningReadChannelDoesNotAdvanceRecentTime | tests/ChannelActivityTrackerTest.cpp | D+A | base | open | —
recentTimeIncludesMattermostRecencyPreferences | tests/ChannelActivityTrackerTest.cpp | D+A | base | open | —
mutedChannelOnlyRequiresAttentionForMention | tests/ChannelActivityTrackerTest.cpp | D+A | base | open | —
threadReplyBelongsToChannelWhenCrtIsOff | tests/ChannelActivityTrackerTest.cpp | D+A | base | open | —
threadReplyStaysOutOfParentChannelWhenCrtIsOn | tests/ChannelActivityTrackerTest.cpp | D+A | base | partial | scripts/check-thread on Linux
explicitMarkUnreadCanMoveWatermarkBackwards | tests/ChannelActivityTrackerTest.cpp | D+A | base | open | —
ownPostDoesNotCreateUnreadState | tests/ChannelActivityTrackerTest.cpp | D+A | base | open | —
ownPostDoesNotReappearFromStaleServerCounters | tests/ChannelActivityTrackerTest.cpp | D+A | base | open | —
ownRootPostDoesNotReappearInCrtRootCounters | tests/ChannelActivityTrackerTest.cpp | D+A | base | open | —
ownReplyCreditSurvivesCrtFallback | tests/ChannelActivityTrackerTest.cpp | D+A | base | open | —
ownPostBeforeFirstMembershipDoesNotMaskLaterUnread | tests/ChannelActivityTrackerTest.cpp | D+A | base | open | —
afterOverlapProvesExactContext | tests/ChannelGapReconciliationTest.cpp | D+A | base | open | —
afterInconsistentOverlapIsRejected | tests/ChannelGapReconciliationTest.cpp | D+A | base | open | —
afterContinuationEdgeProvesAdjacency | tests/ChannelGapReconciliationTest.cpp | D+A | base | open | —
afterUnrelatedContinuationDoesNotInventAdjacency | tests/ChannelGapReconciliationTest.cpp | D+A | base | open | —
beforeOverlapProvesExactContext | tests/ChannelGapReconciliationTest.cpp | D+A | base | open | —
beforeInconsistentOverlapIsRejected | tests/ChannelGapReconciliationTest.cpp | D+A | base | open | —
beforeContinuationEdgeProvesAdjacency | tests/ChannelGapReconciliationTest.cpp | D+A | base | open | —
beforeUnrelatedContinuationDoesNotInventAdjacency | tests/ChannelGapReconciliationTest.cpp | D+A | base | open | —
continuationKeepsUnresolvedGapAfter | tests/ChannelGapReconciliationTest.cpp | D+A | base | open | —
continuationKeepsUnresolvedGapBefore | tests/ChannelGapReconciliationTest.cpp | D+A | base | open | —
provisionalContextReservesUnknownSides | tests/ChannelGapReconciliationTest.cpp | D+A | base | open | —
absolutePageCannotEraseUnprovenGap | tests/ChannelGapReconciliationTest.cpp | D+A | base | open | —
exampleDoesNotCollapseMissingDAndE | tests/ChannelGapReconciliationTest.cpp | D+A | base | open | —
shortRandomMemberPageCannotRedefineLargeCount | tests/ChannelMemberInviteTest.cpp | D+A | base | open | —
effectivePermission_data | tests/ChannelMemberInviteTest.cpp | D+A | base | open | —
effectivePermission | tests/ChannelMemberInviteTest.cpp | D+A | base | partial | docs/checks/manage.md, scripts/check-invite, core/src/manage/permissions.rs
permissionFailuresAndArchivedChannelsHideTheAction_data | tests/ChannelMemberInviteTest.cpp | D+A | base | partial | [Archived history](docs/checks/archive.md), scripts/check-archive, core/src/manage/permissions.rs
permissionFailuresAndArchivedChannelsHideTheAction | tests/ChannelMemberInviteTest.cpp | D+A | base | partial | [Managing membership](docs/checks/manage.md), scripts/check-manage, [Archived history](docs/checks/archive.md), scripts/check-archive, core/src/manage/permissions.rs, core/src/manage/archived.rs
memberDialogOffersSharedPickerWhenAllowed | tests/ChannelMemberInviteTest.cpp | D+A | base | partial | [Managing membership](docs/checks/manage.md), scripts/check-manage
memberDirectoryRetainsPagedRowsAndRoleStateWithoutDialog | tests/ChannelMemberInviteTest.cpp | D+A | base | partial | [Managing membership](docs/checks/manage.md), scripts/check-manage, scripts/check-member-profile, core/src/manage/tests.rs
channelMemberListDisplaysMembershipRoles | tests/ChannelMemberInviteTest.cpp | D+A | base | partial | [Managing membership](docs/checks/manage.md), scripts/check-manage, scripts/check-member-profile, core/src/manage/tests.rs
searchLoadsUncachedChannelRolesInOneBatch | tests/ChannelMemberInviteTest.cpp | D+A | base | partial | [Managing membership](docs/checks/manage.md), scripts/check-manage, scripts/check-member-profile, core/src/manage/tests.rs
channelRolePermissionRequiresBothRights_data | tests/ChannelMemberInviteTest.cpp | D+A | base | open | —
channelRolePermissionRequiresBothRights | tests/ChannelMemberInviteTest.cpp | D+A | base | partial | docs/checks/manage.md, scripts/check-invite, core/src/manage/permissions.rs
channelMemberInlineActionsChangeAdminRole | tests/ChannelMemberInviteTest.cpp | D+A | base | partial | [Managing membership](docs/checks/manage.md), scripts/check-manage, scripts/check-member-profile, core/src/manage/tests.rs
sharedMembershipSearchAndBatchCanRunWithoutPicker | tests/ChannelMemberInviteTest.cpp | D+A | base | partial | docs/checks/manage.md, scripts/check-invite, core/src/manage/permissions.rs
quickPickerPreservesUnsentChipsAndRechecksPermission | tests/ChannelMemberInviteTest.cpp | D+A | base | partial | docs/checks/manage.md, scripts/check-invite, core/src/manage/permissions.rs
quickDirectoryDoesNotRetryRejectedJoinOrCreation | tests/ChannelMemberInviteTest.cpp | D+A | base | partial | [Channel browser](docs/checks/discovery.md), scripts/check-discovery, core/src/discover
existingMembersOutsideTheCacheRemainVisibleAndCannotBeAdded | tests/ChannelMemberInviteTest.cpp | D+A | base | partial | docs/checks/manage.md, scripts/check-invite, core/src/manage/permissions.rs, scripts/check-member-profile, core/src/manage/tests.rs
multipleAdditionsRetainFailuresAndRetryOnlyRemainingPeople | tests/ChannelMemberInviteTest.cpp | D+A | base | partial | docs/checks/manage.md, scripts/check-invite, core/src/manage/permissions.rs
conversationPickerKeepsItsOwnActionsAndSizeLimit | tests/ChannelMemberInviteTest.cpp | D+A | base | partial | [Direct and group chats](docs/checks/chats.md), scripts/check-chats, core/src/discover/chats
inlineCustomStatusUpdatesAndEscapesUserText | tests/ChannelMemberInviteTest.cpp | D+A | base | partial | [Managing membership](docs/checks/manage.md), scripts/check-member-profile, core/src/manage/tests.rs
outOfChannelMentionIsTransientAndInvitable | tests/ChannelMemberInviteTest.cpp | D+A | base | open | —
rawEphemeralDispatchRoutesToConsumerOrFallback | tests/ChannelMemberInviteTest.cpp | D+A | base | open | —
ephemeralHandlerOwnersAreGuardedDuringDispatch | tests/ChannelMemberInviteTest.cpp | D+A | base | open | —
groupConstrainedMentionHasNoInviteAction | tests/ChannelMemberInviteTest.cpp | D+A | base | open | —
membershipPolicySuppressesMentionInvite | tests/ChannelMemberInviteTest.cpp | D+A | base | open | —
headerMembersDialogIsReusedAndCanReopen | tests/ChannelMemberInviteTest.cpp | D+A | base | partial | [Managing membership](docs/checks/manage.md), scripts/check-manage
chatAndThreadMenusHaveResourceIcons | tests/ChannelMemberInviteTest.cpp | D+A | base | open | —
malformedSuccessDoesNotAdmitMembership | tests/ChannelMemberInviteTest.cpp | D+A | base | partial | docs/checks/manage.md, scripts/check-invite, core/src/manage/permissions.rs
mixedNavigationStopsLoadingWhenViewportIsSatisfied | tests/ChannelPostSourceHiddenHistoryTest.cpp | D+A | base | open | —
newestTargetUsesOnePageAndSkipsStartupValidation | tests/ChannelPostSourceHiddenHistoryTest.cpp | D+A | base | open | —
reopeningSourceRehydratesEvictedTail | tests/ChannelPostSourceHiddenHistoryTest.cpp | D+A | base | open | —
navigationExtensionCanOutgrowTheEntireEstimatedSource | tests/ChannelPostSourceHiddenHistoryTest.cpp | D+A | base | open | —
navigationExtensionPublishesOnlyNewSlots | tests/ChannelPostSourceHiddenHistoryTest.cpp | D+A | base | open | —
httpPagination_data | tests/ChannelPostSourceHiddenHistoryTest.cpp | D+A | base | open | —
httpPagination | tests/ChannelPostSourceHiddenHistoryTest.cpp | D+A | base | open | —
paginationAfterFilteringExhaustsTheViewport_data | tests/ChannelPostSourceHiddenHistoryTest.cpp | D+A | base | open | —
paginationAfterFilteringExhaustsTheViewport | tests/ChannelPostSourceHiddenHistoryTest.cpp | D+A | base | open | —
predecessorDemandDuringPrependIsNotAttachedToOldCoordinates | tests/ChannelPostSourceHiddenHistoryTest.cpp | D+A | base | open | —
failedPredecessorRequestStaysUnavailableAndCanRetry | tests/ChannelPostSourceHiddenHistoryTest.cpp | D+A | base | open | —
navigationContextReservesRowsMissingFromRootCounter | tests/ChannelPostSourceHiddenHistoryTest.cpp | D+A | base | open | —
adaptiveCursorFetch_data | tests/ChannelPostSourceHiddenHistoryTest.cpp | D+A | base | open | —
adaptiveCursorFetch | tests/ChannelPostSourceHiddenHistoryTest.cpp | D+A | base | open | —
viewportLoadsPastHiddenPages_data | tests/ChannelPostSourceHiddenHistoryTest.cpp | D+A | base | open | —
viewportLoadsPastHiddenPages | tests/ChannelPostSourceHiddenHistoryTest.cpp | D+A | base | open | —
recoveredConnectionFetchesMissedRootsInOrder | tests/ChannelPostSourceLiveSyncTest.cpp | D+A | base | open | —
transientBackendEventExtendsSemanticTail | tests/ChannelPostSourceLiveSyncTest.cpp | D+A | base | open | —
deletedBodiesRetireTheirSlotsButLiveEvictionDoesNot | tests/ChannelPostSourceLiveSyncTest.cpp | D+A | base | open | —
residentBackendEventIsNotAppendedTwice | tests/ChannelPostSourceLiveSyncTest.cpp | D+A | base | open | —
missingAndInvalidTypesAreUnknown | tests/ChannelRetrievalResponseTest.cpp | D+A | base | open | —
storageRejectsErrorBodies | tests/ChannelRetrievalResponseTest.cpp | D+A | base | open | —
httpErrorAndMalformedSuccessAreIgnored | tests/ChannelRetrievalResponseTest.cpp | D+A | base | open | —
createChannelWithTopicAndPurpose | tests/ChannelTopicTest.cpp | D+A | base | open | —
patchOnlyHeaderAndUpdateCanonicalChannel | tests/ChannelTopicTest.cpp | D+A | base | open | —
propertiesPermissionUsesEffectiveRole | tests/ChannelTopicTest.cpp | D+A | base | open | —
propertiesPatchPreservesUneditedTopic | tests/ChannelTopicTest.cpp | D+A | base | open | —
forbiddenLeavesLocalStateUnchanged | tests/ChannelTopicTest.cpp | D+A | base | open | —
rejectsInvalidLengthWithoutNetwork | tests/ChannelTopicTest.cpp | D+A | base | open | —
editorValidatesLengthAndKeepsFailedEdits | tests/ChannelTopicTest.cpp | D+A | base | open | —
editorClosesOnSuccessfulPatch | tests/ChannelTopicTest.cpp | D+A | base | open | —
customStatusTooltipUsesLiveAccountScopedProfile | tests/ChannelTreeAccountIdentityTest.cpp | D+A | base | open | —
draftCountUpdatesEveryTeamOfTheOwningAccount | tests/ChannelTreeAccountIdentityTest.cpp | D+A | base | open | —
publicAndGroupIconsUsePaletteNotSystemTheme | tests/ChannelTreeAccountIdentityTest.cpp | D+A | base | partial | [Sidebar contrast](docs/checks/appearance.md#readability), src/theme/navigation.rs, scripts/check-themed-mentions
categoryDelegatePreservesAccountForMenuAndAction | tests/ChannelTreeAccountIdentityTest.cpp | D+A | base | partial | [Sidebar checks](docs/checks/sidebar.md)
combinedSearchUpdatesEachBackendWithoutModelReset | tests/ChannelTreeAccountIdentityTest.cpp | D+A | base | open | —
failedAdmissionReportsExactAccount | tests/ChannelTreeAccountIdentityTest.cpp | D+A | base | open | —
teamExecutionContextDoesNotLeakAcrossAccounts | tests/ChannelTreeAccountIdentityTest.cpp | D+A | base | open | —
backendBindingsAreAccountQualified | tests/ChannelTreeAccountIdentityTest.cpp | D+A | base | open | —
unqualifiedRoutingIsLimitedToSingleAccountViews | tests/ChannelTreeAccountIdentityTest.cpp | D+A | base | open | —
accountCatalogKeepsCanonicalChannelsAcrossTeams | tests/ChannelTreeAccountIdentityTest.cpp | D+A | base | open | —
storedConversationAdmissionOnlyNotifiesActualCategoryChanges | tests/ChannelTreeAccountIdentityTest.cpp | D+A | base | open | —
sharedVisibilityUsesAccountCatalogAndCapsReadHistory | tests/ChannelTreeAccountIdentityTest.cpp | D+A | base | open | —
mergedViewRejectsUnqualifiedActionsWithOnlyOneBackendOnline | tests/ChannelTreeAccountIdentityTest.cpp | D+A | base | partial | [Combined sidebar](docs/checks/workspaces.md#combined-sidebar)
searchOnlyTouchesVisibleAccounts | tests/ChannelTreeAccountIdentityTest.cpp | D+A | base | open | —
accountRootTransitionsPreserveTeamOrder | tests/ChannelTreeAccountIdentityTest.cpp | D+A | base | open | —
accountRootsPreserveLiveRowsAndSelection | tests/ChannelTreeAccountIdentityTest.cpp | D+A | base | open | —
contextMenusUseOwningAccountWithCollidingIds | tests/ChannelTreeAccountIdentityTest.cpp | D+A | base | open | —
channelSourcesRetainAccountSignalsButRetireSessionConnections | tests/ChannelTreeAccountIdentityTest.cpp | D+A | base | open | —
watchedQueueAccountRetainsOfflineUserSubscriptions | tests/ChannelTreeAccountIdentityTest.cpp | D+A | base | open | —
accountSourcesReconcileCanonicalStorageWithoutAWidget | tests/ChannelTreeAccountIdentityTest.cpp | D+A | base | open | —
sidebarEventsAffectOnlyTheirOriginatingAccount | tests/ChannelTreeAccountIdentityTest.cpp | D+A | base | open | —
accountRootsSynchronizeLoadedTeamsWithoutExtraModel | tests/ChannelTreeAccountIdentityTest.cpp | D+A | base | open | —
removedTeamIsDetachedBeforeItemDestruction | tests/ChannelTreeAccountIdentityTest.cpp | D+A | base | partial | docs/checks/manage.md, scripts/check-access
mergedViewReusesOriginalTreeAndRoutesByAccount | tests/ChannelTreeAccountIdentityTest.cpp | D+A | base | partial | [Combined sidebar](docs/checks/workspaces.md#combined-sidebar)
mergedVirtualDestinationsRetainTheirOwningAccount | tests/ChannelTreeAccountIdentityTest.cpp | D+A | base | open | —
mergedConversationsReuseChannelTreeRowsAndViewLocalSorting | tests/ChannelTreeAccountIdentityTest.cpp | D+A | base | partial | [Combined sidebar](docs/checks/workspaces.md#combined-sidebar)
categoryLabelTogglesWithOneClick | tests/ChannelTreeDragScrollTest.cpp | D+A | base | partial | [Sidebar checks](docs/checks/sidebar.md)
categoryClickJitterDoesNotStartReorder | tests/ChannelTreeDragScrollTest.cpp | D+A | base | open | —
edgeScrollMovesTheRealSidebarViewportAndContentProbe | tests/ChannelTreeDragScrollTest.cpp | D+A | base | open | —
dropKeepsTheScrolledViewportInsteadOfReturningToSource | tests/ChannelTreeDragScrollTest.cpp | D+A | base | open | —
wheelEventsAreInterceptedOnlyDuringDrag | tests/ChannelTreeDragScrollTest.cpp | D+A | base | open | —
searchFavoriteActionIsInsideEditor | tests/ChannelTreeSearchActivationTest.cpp | D+A | base | partial | [Search](docs/checks/search.md), scripts/check-search
filteredDmAndGmKeepSelectionUntilFilterClears | tests/ChannelTreeSearchActivationTest.cpp | D+A | base | open | —
sendingOrReceivingInRecentCategoryCannotActivateAnotherRow | tests/ChannelTreeSearchActivationTest.cpp | D+A | base | open | —
inlineImagesResolveToLocalFiles | tests/ComposerPreviewMarkdownTest.cpp | D+A | base | open | —
restoredInlineReferencesUseNewUploadIdsAndOriginalOrder | tests/ComposerPreviewMarkdownTest.cpp | D+A | base | open | —
pastedClipboardImagesAppearWithoutInlineMarkdown | tests/ComposerPreviewMarkdownTest.cpp | D+A | base | open | —
removedAttachmentsCannotBeResolved | tests/ComposerPreviewMarkdownTest.cpp | D+A | base | open | —
channelNamesAreSharedAcrossCreationAndConversion | tests/ConversationActionsMenuTest.cpp | D+A | base | open | —
channelCopyLinksUseOwningBackend | tests/ConversationActionsMenuTest.cpp | D+A | base | open | —
threadCopyLinkTargetsRootWithoutLoadingIt | tests/ConversationActionsMenuTest.cpp | D+A | base | open | —
headerAndSidebarExposeExactlyTheSameActions | tests/ConversationActionsMenuTest.cpp | D+A | base | open | —
directAndGroupConversationMenusAreIdenticalAcrossSurfaces | tests/ConversationActionsMenuTest.cpp | D+A | base | open | —
conversionPreservesChannelIdentityAndUpdatesPersistentMenu | tests/ConversationActionsMenuTest.cpp | D+A | base | open | —
conversionUsesCommonTeamsAndPreservesStateOnRejectedRequest | tests/ConversationActionsMenuTest.cpp | D+A | base | open | —
openInNewTabRequestsTheClickedConversation | tests/ConversationActionsMenuTest.cpp | D+A | base | open | —
favoritesStatusAndIconUpdateInBothMenus | tests/ConversationActionsMenuTest.cpp | D+A | base | open | —
historyIsNotANewDesktopNotification | tests/DesktopPostFreshnessPolicyTest.cpp | D | base | pass | core/src/alerts/tests.rs
freshAndSlightlyDelayedEvents | tests/DesktopPostFreshnessPolicyTest.cpp | D | base | pass | core/src/alerts/tests.rs
malformedAndFutureDatedEvents | tests/DesktopPostFreshnessPolicyTest.cpp | D | base | pass | core/src/alerts/tests.rs
channelRootsRespectServerReadCursor | tests/DesktopPostFreshnessPolicyTest.cpp | D | base | pass | [Read checks](docs/checks/read.md), core/src/alerts/tests.rs
crtRepliesUseTheirOwnServerReadCursor | tests/DesktopPostFreshnessPolicyTest.cpp | D | base | pass | core/src/alerts/tests.rs
roundTripsIndependentChannelAndThreadDrafts | tests/DraftStoreTest.cpp | D+A | base | partial | scripts/check-thread on Linux, core/src/drafts.rs two clients on Mattermost Preview, failed delete, edits during sync
roundTripsAttachmentOnlyOrdinaryDraft | tests/DraftStoreTest.cpp | D+A | base | partial | [Attachment checks](docs/checks/files.md), files::intake, storage::tests::encrypted_capture_survives_draft_restart_and_pending_retry
roundTripsMultipleRecoveredDraftsForOneConversation | tests/DraftStoreTest.cpp | D+A | base | open | —
preservesDeletionTombstone | tests/DraftStoreTest.cpp | D+A | base | partial | core/src/drafts.rs two clients on Mattermost Preview, failed delete, edits during sync
rejectsCorruptFile | tests/DraftStoreTest.cpp | D+A | base | open | —
normalizesMattermostStyleQueries | tests/EmojiDialogSupportTest.cpp | D+A | base | partial | core/src/emoji.rs tests
preservesCustomEmojiPunctuationForServerSearch | tests/EmojiDialogSupportTest.cpp | D+A | base | partial | core/src/emoji.rs tests
matchesCanonicalEmojiNames | tests/EmojiDialogSupportTest.cpp | D+A | base | partial | core/src/emoji.rs tests
choosesPlatformLegacyEmojiFonts | tests/EmojiDialogSupportTest.cpp | D+A | base | open | —
preservesFoundryQualifiedFamilyName | tests/EmojiDialogSupportTest.cpp | D+A | base | open | —
reheatsSelectedReactionToTheTop | tests/EmojiDialogSupportTest.cpp | D+A | base | partial | core/src/reactions.rs tests
establishedReactionCoolsMoreSlowly | tests/EmojiDialogSupportTest.cpp | D+A | base | partial | core/src/reactions.rs tests
effectiveUsageCountsAgeInsteadOfGrowingForever | tests/EmojiDialogSupportTest.cpp | D+A | base | partial | core/src/reactions.rs tests
persistedLargeUsageCountsAreAgedOnRestore | tests/EmojiDialogSupportTest.cpp | D+A | base | partial | core/src/reactions.rs tests
popularityMapKeepsOnlyTenHottestEntries | tests/EmojiDialogSupportTest.cpp | D+A | base | partial | core/src/reactions.rs tests
reactionUsageStateRoundTrips | tests/EmojiDialogSupportTest.cpp | D+A | base | partial | core/src/reactions.rs tests
seedsOnlyAnEmptyReactionRanking | tests/EmojiDialogSupportTest.cpp | D+A | base | partial | core/src/reactions.rs tests
dialogRequestsRetainTheirOwnAccountAndRequester | tests/EmojiPickerWidgetTest.cpp | D+A | base | open | —
retainedCatalogSurvivesTransportReplacement | tests/EmojiPickerWidgetTest.cpp | D+A | base | open | —
reactionRankingIsIndependentPerServer | tests/EmojiPickerWidgetTest.cpp | D+A | base | partial | core/src/reactions.rs tests
skinToneModelIsStrict | tests/EmojiPickerWidgetTest.cpp | D+A | base | partial | core/src/emoji.rs tests
genderPreferenceUsesRealWireVariants | tests/EmojiPickerWidgetTest.cpp | D+A | base | partial | core/src/emoji.rs tests
appliesDefaultToneAndOffersLongPressOverride | tests/EmojiPickerWidgetTest.cpp | D+A | base | partial | scripts/android-smoke and [device](docs/checks/emoji-android.png)
downsamplesCustomEmojiWithAntialiasing | tests/EmojiSmoothScalingTest.cpp | D+A | base | partial | core/src/custom.rs integration and decoder tests
forcePngNormalizesSmallMislabeledImages | tests/EmojiSmoothScalingTest.cpp | D+A | base | partial | core/src/custom.rs integration and decoder tests
animationRequiresRealMultipleFrames | tests/EmojiSmoothScalingTest.cpp | D+A | base | partial | core/src/custom.rs integration and decoder tests
preservesAspectRatioAndRejectsRemoteSources | tests/EmojiSmoothScalingTest.cpp | D+A | base | partial | core/src/custom.rs integration and decoder tests
complete | tests/FilePreviewTest.cpp | D+A | base | open | —
publish | tests/FilePreviewTest.cpp | D+A | base | open | —
openingImageGrowsWithoutChangingAspectRatio | tests/FilePreviewTest.cpp | D+A | base | open | —
knownImageDimensionsFitBeforeFirstShow | tests/FilePreviewTest.cpp | D+A | base | open | —
firstGalleryImageOnlyMayResize | tests/FilePreviewTest.cpp | D+A | base | partial | [Gallery](docs/checks/files.md#image-gallery), src/gallery/grid.rs, scripts/check-gallery
pendingOpeningFitRespectsUserResizeAndNavigation | tests/FilePreviewTest.cpp | D+A | base | partial | [Gallery](docs/checks/files.md#image-gallery), src/gallery/grid.rs, scripts/check-gallery
shortcutsUseExistingActionsWithToolbarFocus | tests/FilePreviewTest.cpp | D+A | base | partial | [Gallery](docs/checks/files.md#image-gallery), src/gallery/grid.rs, scripts/check-gallery
savedFileReplacesToolbarSaveWithoutChangingClipboard | tests/FilePreviewTest.cpp | D+A | base | partial | [Gallery](docs/checks/files.md#image-gallery), src/gallery/grid.rs, scripts/check-gallery
fitZoomAndNavigation | tests/FilePreviewTest.cpp | D+A | base | partial | [Gallery](docs/checks/files.md#image-gallery), src/gallery/grid.rs, scripts/check-gallery
remapPreservesWidgetsAndViewport_data | tests/FilteredPostSourceTest.cpp | D+A | base | open | —
remapPreservesWidgetsAndViewport | tests/FilteredPostSourceTest.cpp | D+A | base | open | —
nestedProjectionRemapUsesTheNewWrappedCount | tests/FilteredPostSourceTest.cpp | D+A | base | open | —
initiallyResolvedRowsAreRemovedFromProjection | tests/FilteredPostSourceTest.cpp | D+A | base | open | —
newlyResolvedRejectedRowIsStructurallyRemoved | tests/FilteredPostSourceTest.cpp | D+A | base | open | —
contiguousHiddenRowsAreFilteredWithOneStructuralSignal | tests/FilteredPostSourceTest.cpp | D+A | base | open | —
rejectionSurvivesBodyEviction | tests/FilteredPostSourceTest.cpp | D+A | base | open | —
requestsTranslateAcrossRejectedRows | tests/FilteredPostSourceTest.cpp | D+A | base | open | —
sourceInsertRemoveKeepsFilteredCoordinates | tests/FilteredPostSourceTest.cpp | D+A | base | open | —
filteringRowAboveViewportLockPreservesTargetPosition | tests/FilteredPostSourceTest.cpp | D+A | base | open | —
threadLabelHasNoTypeGlyphPrefix | tests/FollowingPresentationTest.cpp | D+A | base | open | —
emptySnippetUsesOnlyChannelName | tests/FollowingPresentationTest.cpp | D+A | base | open | —
tooltipUsesOnlyFirstMessageLine | tests/FollowingPresentationTest.cpp | D+A | base | open | —
unreadConversationNavigationNeverTargetsCrtReplies | tests/FollowingPresentationTest.cpp | D+A | base | open | —
activationFlashesOnlyUnreadAttentionPosts | tests/FollowingPresentationTest.cpp | D+A | base | open | —
activationRespectsThreadAndSyntheticMentionIdentity | tests/FollowingPresentationTest.cpp | D+A | base | open | —
unreadViewPreservesFollowingRows | tests/FollowingPresentationTest.cpp | D+A | base | partial | core/src/activity.rs tests for activity snapshots and projection tiers, [Activity](docs/checks/activity.md), scripts/check-activity
unreadViewChannelsExcludeDirectMessagesAndReadChannels | tests/FollowingPresentationTest.cpp | D+A | base | partial | core/src/activity.rs tests for activity snapshots and projection tiers, [Activity](docs/checks/activity.md), scripts/check-activity
unreadViewMutedIsOnlyAnInclusionModifier | tests/FollowingPresentationTest.cpp | D+A | base | partial | [Activity](docs/checks/activity.md), scripts/check-activity
unreadViewSortsFollowingBeforeChannelsAndReadThreadsLast | tests/FollowingPresentationTest.cpp | D+A | base | partial | core/src/activity.rs tests for activity snapshots and projection tiers, [Activity](docs/checks/activity.md), scripts/check-activity
unreadViewSortTiesAreStableAndSourceDriven | tests/FollowingPresentationTest.cpp | D+A | base | partial | [Activity](docs/checks/activity.md), scripts/check-activity
unreadViewUnknownActivitySortsLastWithinItsGroup | tests/FollowingPresentationTest.cpp | D+A | base | partial | [Activity](docs/checks/activity.md), scripts/check-activity
mutedAttentionKeepsExplicitlyFollowedThreads | tests/FollowingPresentationTest.cpp | D+A | base | partial | [Activity](docs/checks/activity.md), scripts/check-activity
repeatedOpenConversationActivationPreservesViewport | tests/FollowingPresentationTest.cpp | D+A | base | open | —
textFilterCanTemporarilySuspendUnreadGate | tests/FollowingPresentationTest.cpp | D+A | base | open | —
textFilterStillCountsAsAnActiveFilterWhenUnreadGateIsSuspended | tests/FollowingPresentationTest.cpp | D+A | base | open | —
leadingDestinationsIgnoreUnreadGateButRespectTextFilter | tests/FollowingPresentationTest.cpp | D+A | base | open | —
leadingDestinationOrderIsStableAndComplete | tests/FollowingPresentationTest.cpp | D+A | base | open | —
snippetRemainsCompact | tests/FollowingPresentationTest.cpp | D+A | base | open | —
attachmentsAndEarlyMultilineGrowthDoNotOverlapToolbar | tests/FormattingToolbarOverlayTest.cpp | D+A | base | open | —
pinnedPanelReservesSpaceUntilExplicitlyHidden | tests/FormattingToolbarOverlayTest.cpp | D+A | base | open | —
previewExpandsUpwardAndTracksGrowingEditor | tests/FormattingToolbarOverlayTest.cpp | D+A | base | partial | [Linux composer](docs/checks/composer.md)
focusTransitionsDoNotResizeChatViewport | tests/FormattingToolbarOverlayTest.cpp | D+A | base | open | —
copyLinkStillUsesTeamIndependentRedirect | tests/ForwardPostDialogTest.cpp | D+A | base | pass | core/src/revise.rs redirect and linked_post tests
copiedPostLinksStayOnTheirOwnBackend | tests/ForwardPostDialogTest.cpp | D+A | base | partial | core/src/forward.rs, [Linux forward](docs/checks/composer.md)
sessionRetirementDisablesForwardingBeforeDestruction | tests/ForwardPostDialogTest.cpp | D+A | base | open | —
publicOriginListsKnownDestinationsAndFilters | tests/ForwardPostDialogTest.cpp | D+A | base | partial | core/src/forward.rs, [Linux forward](docs/checks/composer.md)
lateProfileResolutionUpdatesOnlyTheDmRow | tests/ForwardPostDialogTest.cpp | D+A | base | open | —
serviceRejectsUnavailableDestinationsBeforeTransport | tests/ForwardPostDialogTest.cpp | D+A | base | open | —
forwardingUsesCanonicalUrlInRealPostPayload_data | tests/ForwardPostDialogTest.cpp | D+A | base | partial | core/src/forward.rs, [Linux forward](docs/checks/composer.md)
forwardingUsesCanonicalUrlInRealPostPayload | tests/ForwardPostDialogTest.cpp | D+A | base | partial | core/src/forward.rs, [Linux forward](docs/checks/composer.md)
incomingForwardIndicatorIsIndependentOfOutgoingSetting_data | tests/ForwardPostDialogTest.cpp | D+A | base | partial | core/src/forward.rs, [Linux forward](docs/checks/composer.md)
incomingForwardIndicatorIsIndependentOfOutgoingSetting | tests/ForwardPostDialogTest.cpp | D+A | base | partial | core/src/forward.rs, [Linux forward](docs/checks/composer.md)
standaloneModeDoesNotDropAttachments | tests/ForwardPostDialogTest.cpp | D+A | base | partial | core/src/forward.rs, [Linux forward](docs/checks/composer.md)
privateOriginOnlyOffersItsOwnChannel | tests/ForwardPostDialogTest.cpp | D+A | base | partial | core/src/forward.rs, [Linux forward](docs/checks/composer.md)
releaseHeldResponses | tests/HttpConnectorSessionTest.cpp | D+A | base | pass | [Transport](docs/checks/transport.md), core/src/transport/tests.rs, scripts/check-desktop-chat
simultaneousContextsDoNotShareAuthentication | tests/HttpConnectorSessionTest.cpp | D+A | base | pass | [Transport](docs/checks/transport.md), core/src/transport/tests.rs, scripts/check-desktop-chat
completeCacheEntryIsAccountAndUrlScoped | tests/HttpConnectorSessionTest.cpp | D+A | base | pass | [Private media cache](docs/checks/transport.md#private-media-cache), transport::tests::assets
anonymousConnectorDoesNotReplayResponseCookies | tests/HttpConnectorSessionTest.cpp | D+A | base | pass | [Transport](docs/checks/transport.md), core/src/transport/tests.rs, scripts/check-desktop-chat
postDeletionTrackingDoesNotCrossHttpConnectors | tests/HttpConnectorSessionTest.cpp | D+A | base | pass | live::tests::one_shot_local_deletions_are_isolated_and_remote_placeholders_are_clean, live::retry::tests::account_stop_and_retry_wake_only_their_own_worker
accountResetCancelsOnlyItsBoundConnectors | tests/HttpConnectorSessionTest.cpp | D+A | base | pass | [Transport](docs/checks/transport.md), core/src/transport/tests.rs, scripts/check-desktop-chat
reconnectOfOneAccountDoesNotRestartOtherAccount | tests/HttpConnectorSessionTest.cpp | D+A | base | pass | [Transport](docs/checks/transport.md), core/src/transport/tests.rs, scripts/check-desktop-chat
redirectedOriginCannotModifyContextCookies | tests/HttpConnectorSessionTest.cpp | D+A | base | pass | [Transport](docs/checks/transport.md), core/src/transport/tests.rs, scripts/check-desktop-chat
empty | tests/ImageGridLayoutTest.cpp | D+A | base | partial | [Gallery](docs/checks/files.md#image-gallery), src/gallery/grid.rs, scripts/check-gallery
justifiedRow | tests/ImageGridLayoutTest.cpp | D+A | base | partial | [Gallery](docs/checks/files.md#image-gallery), src/gallery/grid.rs, scripts/check-gallery
manyAndExtremeImages | tests/ImageGridLayoutTest.cpp | D+A | base | partial | [Gallery](docs/checks/files.md#image-gallery), src/gallery/grid.rs, scripts/check-gallery
narrowWidthAddsRows | tests/ImageGridLayoutTest.cpp | D+A | base | partial | [Gallery](docs/checks/files.md#image-gallery), src/gallery/grid.rs, scripts/check-gallery
roundTripTamperAndContextBinding | tests/LocalMessageCryptoTest.cpp | D+A | base | open | —
noKeyNoPersistence | tests/LocalMessageCryptoTest.cpp | D+A | base | open | —
unrelatedEndpointsAreNotTracked | tests/LocalPostDeleteTrackerTest.cpp | D+A | base | pass | [Deletion origins](docs/checks/transport.md#deletion-origins), live::tests::one_shot_local_deletions_are_isolated_and_remote_placeholders_are_clean, scripts/check-actions, scripts/check-batch
localAndRemoteDeletesOfSameIdHaveIndependentSemantics | tests/LocalPostDeleteTrackerTest.cpp | D+A | base | pass | [Deletion origins](docs/checks/transport.md#deletion-origins), live::tests::one_shot_local_deletions_are_isolated_and_remote_placeholders_are_clean, scripts/check-actions, scripts/check-batch
resettingOneStorageLeavesOtherAccountsDeletionIntact | tests/LocalPostDeleteTrackerTest.cpp | D+A | base | pass | [Deletion origins](docs/checks/transport.md#deletion-origins), live::tests::one_shot_local_deletions_are_isolated_and_remote_placeholders_are_clean, scripts/check-actions, scripts/check-batch
failedDeleteClearsOnlyItsOwnAccount | tests/LocalPostDeleteTrackerTest.cpp | D+A | base | pass | [Deletion origins](docs/checks/transport.md#deletion-origins), live::tests::one_shot_local_deletions_are_isolated_and_remote_placeholders_are_clean, scripts/check-actions, scripts/check-batch
routineDiagnosticsAreOptIn | tests/LoggingConfigurationTest.cpp | D+A | base | open | —
commandLineEnablesDiagnostics | tests/LoggingConfigurationTest.cpp | D+A | base | open | —
allQtCategoriesGetMonotonicMillisecondTimestamps | tests/LoggingConfigurationTest.cpp | D+A | base | open | —
signInTabOrderMatchesVisibleFields | tests/LoginBootstrapTest.cpp | D+A | base | partial | [Sign-in](docs/checks/signin.md), scripts/smoke, scripts/check-login, scripts/check-login-options, scripts/check-login-http
rejectsFailedAndIdentityFreeResponses | tests/LoginBootstrapTest.cpp | D+A | base | pass | core/src/auth/tests.rs password_requires_a_valid_profile_and_matching_session, saved_and_manual_token_errors_keep_the_cause_and_only_expire_on_api_rejection and temporary_outages_and_gateways_keep_saved_verification_pending
corporateVpnGatewaysCannotInvalidateSavedTokens | tests/LoginBootstrapTest.cpp | D+A | base | pass | auth::tests::distinguish_vpn_outage_and_expired_session, accounts::tests::probe_can_only_invalidate_on_confirmed_expiry_or_identity_change, scripts/check-session
migrationVersionRegistryAndIncompleteLegacyPreservation | tests/LoginBootstrapTest.cpp | D+A | base | partial | core/src/accounts.rs versioned_identity_and_migration and isolated local_conversation
additionalAccountLoginNeverAutoRestoresLastUsedToken | tests/LoginBootstrapTest.cpp | D+A | base | partial | [Sign-in](docs/checks/signin.md), scripts/smoke
reauthenticationEditorIsBoundToSavedAccount | tests/LoginBootstrapTest.cpp | D+A | base | partial | [Recovery](docs/checks/signin.md), scripts/check-session, scripts/check-restore, scripts/check-servers, scripts/check-login-options
accountLoginValidatesAndRetries | tests/LoginBootstrapTest.cpp | D+A | base | partial | [Sign-in](docs/checks/signin.md), scripts/smoke, scripts/check-login, scripts/check-login-options, scripts/check-login-http
accountLoginCancelsBeforeRetry | tests/LoginBootstrapTest.cpp | D+A | base | partial | [Recovery](docs/checks/signin.md), scripts/check-session, scripts/check-restore
canCancelInFlightSavedSessionAndConnectToAnotherServer | tests/LoginBootstrapTest.cpp | D+A | base | partial | [Recovery](docs/checks/signin.md), scripts/check-session, scripts/check-restore
doesNotEnterMainWindowWithEmptyProfileAndRecoversOnRetry | tests/LoginBootstrapTest.cpp | D+A | base | partial | [Recovery](docs/checks/signin.md), scripts/check-session, scripts/check-restore
emptyAndHugeExtent | tests/LongListCoreTest.cpp | D+A | base | open | —
structuralMutationsMatchDenseOracle | tests/LongListCoreTest.cpp | D+A | base | open | —
viewportRangesAndSeek | tests/LongListCoreTest.cpp | D+A | base | open | —
prefetchUsesHalfScreenCapacity_data | tests/LongListCoreTest.cpp | D+A | base | open | —
prefetchUsesHalfScreenCapacity | tests/LongListCoreTest.cpp | D+A | base | open | —
missingRunsAndCompletionProgress | tests/LongListCoreTest.cpp | D+A | base | open | —
structuralDemandAndMeasurementLifetime | tests/LongListCoreTest.cpp | D+A | base | open | —
residentBudgetAndViewportProtection | tests/LongListCoreTest.cpp | D+A | base | open | —
seekGenerationsFollowLogicalIdentity | tests/LongListCoreTest.cpp | D+A | base | open | —
viewportLockReflowAndRemapping | tests/LongListCoreTest.cpp | D+A | base | open | —
syncPlanAndRestorePriority | tests/LongListCoreTest.cpp | D+A | base | open | —
actualGeometryVisibilityAndScrollMapping | tests/LongListCoreTest.cpp | D+A | base | open | —
normalizedLockAndBoundaryAlignment | tests/LongListCoreTest.cpp | D+A | base | open | —
explicitEndIntentAndStructuralAnchors | tests/LongListCoreTest.cpp | D+A | base | open | —
anchorsSurviveStructuralAndHeightChanges | tests/LongListCoreTest.cpp | D+A | base | open | —
removalBeforeViewportPreservesConcreteRow | tests/LongListWidgetRemovalTest.cpp | D+A | base | open | —
removingCurrentRowPromotesFollowingIdentity | tests/LongListWidgetRemovalTest.cpp | D+A | base | open | —
removingTailKeepsStickyBottomOnNewestRemainingRow | tests/LongListWidgetRemovalTest.cpp | D+A | base | open | —
removingMiddleRowsKeepsStickyBottomAndClosesGap | tests/LongListWidgetRemovalTest.cpp | D+A | base | open | —
removingPhantomOldestPrefixEliminatesBlankTop | tests/LongListWidgetRemovalTest.cpp | D+A | base | open | —
identityRemapKeepsConcreteWidgetsAndViewportLock | tests/LongListWidgetRemovalTest.cpp | D+A | base | open | —
identityRemapCommitsCardinalityAtomically_data | tests/LongListWidgetRemovalTest.cpp | D+A | base | open | —
identityRemapCommitsCardinalityAtomically | tests/LongListWidgetRemovalTest.cpp | D+A | base | open | —
firstPopulationDoesNotInventBottomAnchor | tests/LongListWidgetRemovalTest.cpp | D+A | base | open | —
semanticBottomAnchorDoesNotFollowNewReplies | tests/LongListWidgetTest.cpp | D+A | base | open | —
semanticCentreAnchorPreservesSignedOffsetWhenTallRowChanges | tests/LongListWidgetTest.cpp | D+A | base | open | —
uniformGeometryMapsMiddleToMiddle | tests/LongListWidgetTest.cpp | D+A | base | open | —
singleRowReplacementKeepsOtherWidgetsAndStickyBottom | tests/LongListWidgetTest.cpp | D+A | base | open | —
transientReplacementHeightSettlesBeforeVisibleSwap | tests/LongListWidgetTest.cpp | D+A | base | open | —
heightChangingReplacementDoesNotDisableViewportUpdates | tests/LongListWidgetTest.cpp | D+A | base | open | —
explicitGeometryCommitIsImmediate | tests/LongListWidgetTest.cpp | D+A | base | open | —
itemVisibilityUsesSemanticEdges | tests/LongListWidgetTest.cpp | D+A | base | open | —
pixelScrollInsideSameDemandDoesNotRetryMissingRange | tests/LongListWidgetTest.cpp | D+A | base | open | —
pendingRequestsTrackSynchronousCompletionAndReset | tests/LongListWidgetTest.cpp | D+A | base | open | —
noOpLayoutRequestDoesNotRetryMissingRange | tests/LongListWidgetTest.cpp | D+A | base | open | —
hoverOverlayUsesPaletteHighlight | tests/LongListWidgetTest.cpp | D+A | base | open | —
hoverHighlightOverrideDoesNotChangePhysicalHoverState | tests/LongListWidgetTest.cpp | D+A | base | open | —
hoverStateFollowsLatestTopLevelItem | tests/LongListWidgetTest.cpp | D+A | base | open | —
immediateTailPositionWinsQueuedInitialSync | tests/LongListWidgetTest.cpp | D+A | base | open | —
missingItemsRequestContiguousViewportDemand | tests/LongListWidgetTest.cpp | D+A | base | open | —
measuredHeightChangesPrefetchDemand | tests/LongListWidgetTest.cpp | D+A | base | open | —
materializationIsBoundedWithoutPlaceholderRows | tests/LongListWidgetTest.cpp | D+A | base | open | —
visitedRowsStayMaterializedUntilBudgetIsReached | tests/LongListWidgetTest.cpp | D+A | base | open | —
tinyThumbDragInsideResidentWindowDoesNotSnapToEnd | tests/LongListWidgetTest.cpp | D+A | base | open | —
resolvedSeekNearBoundaryMaterializesWholeViewport_data | tests/LongListWidgetTest.cpp | D+A | base | open | —
resolvedSeekNearBoundaryMaterializesWholeViewport | tests/LongListWidgetTest.cpp | D+A | base | open | —
absoluteSliderMoveStartsSparseSeek | tests/LongListWidgetTest.cpp | D+A | base | open | —
newerSparseSeekOwnsOverlappingPendingRange | tests/LongListWidgetTest.cpp | D+A | base | open | —
offTargetSeekProgressRetriggersDemand | tests/LongListWidgetTest.cpp | D+A | base | open | —
unresolvedSeekViewportDoesNotPollWithoutProgress | tests/LongListWidgetTest.cpp | D+A | base | open | —
ordinaryBlankViewportDoesNotPollWithoutProgress | tests/LongListWidgetTest.cpp | D+A | base | open | —
openingShortEstimatedListKeepsNewestVisibleAfterMaterialization | tests/LongListWidgetTest.cpp | D+A | base | open | —
endIntentSurvivesInitiallyUnscrollableGeometry | tests/LongListWidgetTest.cpp | D+A | base | open | —
stickyBottomSurvivesMeasurementAndTailGrowth | tests/LongListWidgetTest.cpp | D+A | base | open | —
appendedTailCanPreserveVisibleContentBeforeExplicitFollow | tests/LongListWidgetTest.cpp | D+A | base | open | —
prependShiftsLogicalAnchorWithoutMovingContent | tests/LongListWidgetTest.cpp | D+A | base | open | —
prependKeepsStickyBottomOnSameNewestItem | tests/LongListWidgetTest.cpp | D+A | base | open | —
viewportLockPreservesAndRealignsPhysicalGeometry | tests/LongListWidgetTest.cpp | D+A | base | open | —
oversizedNavigationTargetTopAlignsAfterMaterialization | tests/LongListWidgetTest.cpp | D+A | base | open | —
centeredLastItemUsesNewestEdgeWhenItFits | tests/LongListWidgetTest.cpp | D+A | base | open | —
unavailableMeasuredItemResetsEstimateWithoutMovingLock | tests/LongListWidgetTest.cpp | D+A | base | open | —
bodyAvailabilityDropRerequestsSameLogicalIdentity | tests/LongListWidgetTest.cpp | D+A | base | open | —
viewportLockScalesRelativeYAcrossResize | tests/LongListWidgetTest.cpp | D+A | base | open | —
viewportLockRemapKeepsScreenPosition | tests/LongListWidgetTest.cpp | D+A | base | open | —
lateGeometryCannotLeaveViewportWithoutMaterializedItems | tests/LongListWidgetTest.cpp | D+A | base | open | —
emojiSettingsFollowTheirPurpose | tests/MLOptionsTest.cpp | D+A | base | open | —
soundSettingsTransaction | tests/MLOptionsTest.cpp | D+A | base | pass | [Sound tests](docs/checks/notifications.md#event-sounds)
customSchemeCatalogAndSettingsTransaction | tests/MLOptionsTest.cpp | D+A | base | partial | [custom palettes](docs/checks/appearance.md#custom-palettes), scripts/check-palettes
desktopAppearanceModeSelectsOnlyItsMappedPalette | tests/MLOptionsTest.cpp | D+A | base | open | —
boolOption | tests/MLOptionsTest.cpp | D+A | base | open | —
intOption | tests/MLOptionsTest.cpp | D+A | base | open | —
doubleOption | tests/MLOptionsTest.cpp | D+A | base | open | —
stringOption | tests/MLOptionsTest.cpp | D+A | base | open | —
variantOverloads | tests/MLOptionsTest.cpp | D+A | base | open | —
declarativeEditingSession | tests/MLOptionsTest.cpp | D+A | base | open | —
plainValueRoundTrip | tests/MLOptionsTest.cpp | D+A | base | open | —
publishAvailability | tests/ManualUnreadReadStateTest.cpp | D+A | base | open | —
equalCardinalitySourceReplacementDiscardsOldAvailabilityAndWidgets | tests/ManualUnreadReadStateTest.cpp | D+A | base | open | —
channelManualUnreadIsConsumedByReadThroughAtEnd | tests/ManualUnreadReadStateTest.cpp | D+A | base | partial | [Read checks](docs/checks/read.md)
threadManualUnreadAdvancesPastTheMarker | tests/ManualUnreadReadStateTest.cpp | D+A | base | partial | [Thread checks](docs/checks/threads.md)
dmGmRootReadLeavesHiddenThreadUnread_data | tests/ManualUnreadReadStateTest.cpp | D+A | base | open | —
dmGmRootReadLeavesHiddenThreadUnread | tests/ManualUnreadReadStateTest.cpp | D+A | base | open | —
visibleMarkRequiresExitAndReentry | tests/ManualUnreadVisibilityGateTest.cpp | D+A | base | partial | [Read checks](docs/checks/read.md)
highWaterOnlyAfterExitAndReleasedByIdentity | tests/ManualUnreadVisibilityGateTest.cpp | D+A | base | partial | [Read checks](docs/checks/read.md)
newMarkerInvalidatesPreviousHighWater | tests/ManualUnreadVisibilityGateTest.cpp | D+A | base | partial | [Read checks](docs/checks/read.md)
initiallyHiddenMarkReadsOnFirstEntry | tests/ManualUnreadVisibilityGateTest.cpp | D+A | base | partial | [Read checks](docs/checks/read.md)
missingCredentialsFailClosed | tests/McpStdioBridgeTest.cpp | D+A | base | open | —
forwardsJsonRpcAndDoesNotRespondToNotifications | tests/McpStdioBridgeTest.cpp | D+A | base | open | —
completionRangeReplacesTheFullToken | tests/MentionAutocompleteTest.cpp | D+A | base | partial | scripts/check-compose and core/src/completion.rs
emojiCompletionPreservesPunctuationAndUsesCanonicalNames | tests/MentionAutocompleteTest.cpp | D+A | base | partial | scripts/check-compose and core/src/completion.rs
matchingUsesMattermostStylePrefixes | tests/MentionAutocompleteTest.cpp | D+A | base | partial | scripts/check-compose and core/src/completion.rs, [Composer](docs/checks/composer.md), scripts/check-completion, core/src/completion/references/tests.rs
localCandidatesAreBoundedToChannelMembers | tests/MentionAutocompleteTest.cpp | D+A | base | partial | [Composer](docs/checks/composer.md), scripts/check-completion, core/src/completion/references/tests.rs
bubbleMeasurementDoesNotRelayoutDisplayedDocument | tests/MessageContentWidgetTest.cpp | D+A | base | open | —
wrappedProseCannotScrollIndependently | tests/MessageContentWidgetTest.cpp | D+A | base | open | —
codeOverlayDoesNotAffectLayoutAndCopiesFullSource | tests/MessageContentWidgetTest.cpp | D+A | base | open | —
codeOptionsFormatAndRestoreSource | tests/MessageContentWidgetTest.cpp | D+A | base | open | —
longCodeCanExpandWithoutVerticalScrolling | tests/MessageContentWidgetTest.cpp | D+A | base | open | —
hiddenInlineImageDoesNotRequestPreview | tests/MessageContentWidgetTest.cpp | D+A | base | open | —
longQuoteCanExpandInPlaceAndKeepsWheelInTimeline | tests/MessageContentWidgetTest.cpp | D+A | base | open | —
quoteParagraphsSeparatedByBlankLinesShareOneBar | tests/MessageContentWidgetTest.cpp | D+A | base | open | —
shortQuoteHasNoExpandAction | tests/MessageContentWidgetTest.cpp | D+A | base | open | —
inlineCodeRequestsInstalledFixedPitchFont | tests/MessageContentWidgetTest.cpp | D+A | base | open | —
emojiShortcodesRemainLiteralInMarkdownCode | tests/MessageContentWidgetTest.cpp | D+A | base | partial | src/markdown.rs tests and [preview](docs/checks/compose.png)
inlineCodeBackgroundFollowsPalette | tests/MessageContentWidgetTest.cpp | D+A | base | partial | [Live theme checks](docs/checks/appearance.md#theme-verification), scripts/check-theme-editor, scripts/check-themed-mentions
longPlainTokenWrapsAnywhere | tests/MessageContentWidgetTest.cpp | D+A | base | open | —
oneLineHeightIsStableAfterOwnerLayoutSettles | tests/MessageContentWidgetTest.cpp | D+A | base | open | —
wrappedTextReportsSettledHeight | tests/MessageContentWidgetTest.cpp | D+A | base | open | —
draggingExternalLinkRequestsUriDrag | tests/MessageContentWidgetTest.cpp | D+A | base | open | —
internalMentionLinkIsNotDraggable | tests/MessageContentWidgetTest.cpp | D+A | base | open | —
richTextBackgroundLetsPostHoverShowThrough | tests/MessageContentWidgetTest.cpp | D+A | base | open | —
markdownListRemainsStructuralAfterMaterialization | tests/MessageContentWidgetTest.cpp | D+A | base | open | —
paletteChangeDefersContentRebuild | tests/MessageContentWidgetTest.cpp | D+A | base | partial | [Live theme checks](docs/checks/appearance.md#theme-verification), scripts/check-theme-editor, scripts/check-themed-mentions
inheritedTargetFontStillRebuildsRichText | tests/MessageContentWidgetTest.cpp | D+A | base | open | —
chatFontChangesMaterializedContentLive | tests/MessageContentWidgetTest.cpp | D+A | base | partial | [Text and message layout](docs/checks/appearance.md#text-and-message-layout), scripts/check-typography
codeFontFamilyChangesMaterializedFences | tests/MessageContentWidgetTest.cpp | D+A | base | partial | [Text and message layout](docs/checks/appearance.md#text-and-message-layout), scripts/check-typography
fencedCodeUsesExplicitChatFontSize | tests/MessageContentWidgetTest.cpp | D+A | base | partial | [Text and message layout](docs/checks/appearance.md#text-and-message-layout), scripts/check-typography
markdownHeadingAndCodeScaleWithChatText | tests/MessageContentWidgetTest.cpp | D+A | base | open | —
inlineUnicodeEmojiUsesLargerFont | tests/MessageContentWidgetTest.cpp | D+A | base | open | —
emojiToolTipsSurviveMessageRendering | tests/MessageContentWidgetTest.cpp | D+A | base | open | —
inlineCustomEmojiUsesFontRelativeSizeAndMiddleAlignment | tests/MessageContentWidgetTest.cpp | D+A | base | partial | [Inline, code and reaction](docs/checks/emoji-custom.png)
emojiOnlyUnicodeUsesJumboFont | tests/MessageContentWidgetTest.cpp | D+A | base | open | —
emojiOnlyCustomEmojiUsesJumboImage | tests/MessageContentWidgetTest.cpp | D+A | base | open | —
animatedEmojiRepaintsOnlyItsFrame_data | tests/MessageContentWidgetTest.cpp | D+A | base | open | —
animatedEmojiRepaintsOnlyItsFrame | tests/MessageContentWidgetTest.cpp | D+A | base | open | —
jumboCustomEmojiDoesNotUpscalePastNativeBitmap | tests/MessageContentWidgetTest.cpp | D+A | base | open | —
longInlineCodeWrapsAnywhere | tests/MessageContentWidgetTest.cpp | D+A | base | open | —
fencedCodeGetsOwnHorizontalScrollArea | tests/MessageContentWidgetTest.cpp | D+A | base | open | —
multilineCodeKeepsAllLinesVisibleAboveScrollbar | tests/MessageContentWidgetTest.cpp | D+A | base | open | —
fencedJsonSelectsJsonHighlighter | tests/MessageContentWidgetTest.cpp | D+A | base | open | —
unknownLanguageStillGetsCodeWidget | tests/MessageContentWidgetTest.cpp | D+A | base | open | —
promotedMultilineBackticksUseCodeWidget | tests/MessageContentWidgetTest.cpp | D+A | base | open | —
personalSoundRecognitionUsesOriginalMarkdown | tests/MessageFormatterTest.cpp | D+A | base | pass | [Sound tests](docs/checks/notifications.md#event-sounds)
pastedNumberedItemsUseNativeListAndLinkColor | tests/MessageFormatterTest.cpp | D+A | base | open | —
linksExposeActualTargetsAsToolTips | tests/MessageFormatterTest.cpp | D+A | base | open | —
multilineSingleBacktickCodeBecomesPreformattedBlock | tests/MessageFormatterTest.cpp | D+A | base | open | —
explicitLineBreaksRemainVisible | tests/MessageFormatterTest.cpp | D+A | base | open | —
quotedLineBreaksRemainVisible | tests/MessageFormatterTest.cpp | D+A | base | open | —
bulletedListRemainsStructural | tests/MessageFormatterTest.cpp | D+A | base | open | —
numberedListRemainsStructural | tests/MessageFormatterTest.cpp | D+A | base | open | —
singleLineInlineCodeStaysInline | tests/MessageFormatterTest.cpp | D+A | base | open | —
fencedCodePreservesLineBreaksQuotesAndAmpersands | tests/MessageFormatterTest.cpp | D+A | base | open | —
rawHtmlIsNotInterpreted | tests/MessageFormatterTest.cpp | D+A | base | open | —
bareUrlIsClickable | tests/MessageFormatterTest.cpp | D+A | base | open | —
longPercentEncodedBareUrlIsClickable | tests/MessageFormatterTest.cpp | D+A | base | open | —
mattermostHashtags | tests/MessageFormatterTest.cpp | D+A | base | open | —
inlineCodeUrlIsNotLinkified | tests/MessageFormatterTest.cpp | D+A | base | open | —
markdownLinkIsClickable | tests/MessageFormatterTest.cpp | D+A | base | open | —
classicSmileyRecognition | tests/MessageFormatterTest.cpp | D+A | base | open | —
classicSmileysArePresentationOnly | tests/MessageFormatterTest.cpp | D+A | base | open | —
unicodeEmojiAliasIsExpanded | tests/MessageFormatterTest.cpp | D+A | base | partial | src/markdown.rs tests and [preview](docs/checks/compose.png)
customEmojiStaysInline | tests/MessageFormatterTest.cpp | D+A | base | partial | [Inline, code and reaction](docs/checks/emoji-custom.png)
externalPreviewRasterIsBounded | tests/MessageFormatterTest.cpp | D+A | base | open | —
largeMarkdownImageGetsOwnParagraph | tests/MessageFormatterTest.cpp | D+A | base | open | —
largeMarkdownImageAfterTextGetsOwnParagraph | tests/MessageFormatterTest.cpp | D+A | base | open | —
largeMarkdownImageDoesNotInflateTextLine | tests/MessageFormatterTest.cpp | D+A | base | open | —
runtimeCustomEmojiRegistryIsScopedAndResettable | tests/MessageFormatterTest.cpp | D+A | base | partial | src/art.rs tests and scripts/check-compose
prunedCustomEmojiMetadataBecomesLazyMiss | tests/MessageFormatterTest.cpp | D+A | base | partial | src/art.rs tests and scripts/check-compose
runtimeCustomEmojiMetadataCacheIsBounded | tests/MessageFormatterTest.cpp | D+A | base | open | —
manyCustomEmojiDoNotRemapSkinVariadicEmoji | tests/MessageFormatterTest.cpp | D+A | base | open | —
typedClassicSmileysAreReversibleAndSerializeAsShortcodes | tests/MessageTextEditWidgetTest.cpp | D+A | base | open | —
linkDialogHasWideFieldsAndUsesSelectedText | tests/MessageTextEditWidgetTest.cpp | D+A | base | partial | core/src/markup.rs and [formatting checks](docs/checks/composer.md#formatting-and-links)
linkDialogEditsTextAndAddress | tests/MessageTextEditWidgetTest.cpp | D+A | base | partial | core/src/markup.rs and [formatting checks](docs/checks/composer.md#formatting-and-links)
linkDialogFallsBackToUrlAndCancelsWithoutEditing | tests/MessageTextEditWidgetTest.cpp | D+A | base | partial | core/src/markup.rs and [formatting checks](docs/checks/composer.md#formatting-and-links)
markdownInlineHelpersWrapSelection | tests/MessageTextEditWidgetTest.cpp | D+A | base | partial | core/src/markup.rs and [formatting checks](docs/checks/composer.md#formatting-and-links)
emphasisLeavesBoundaryWhitespaceOutsideMarkers | tests/MessageTextEditWidgetTest.cpp | D+A | base | partial | core/src/markup.rs and [formatting checks](docs/checks/composer.md#formatting-and-links)
inlineCodeShortcutWrapsSelection | tests/MessageTextEditWidgetTest.cpp | D+A | base | partial | core/src/markup.rs and [formatting checks](docs/checks/composer.md#formatting-and-links)
formattingKeyboardShortcuts_data | tests/MessageTextEditWidgetTest.cpp | D+A | base | partial | core/src/markup.rs and [formatting checks](docs/checks/composer.md#formatting-and-links)
formattingKeyboardShortcuts | tests/MessageTextEditWidgetTest.cpp | D+A | base | partial | core/src/markup.rs and [formatting checks](docs/checks/composer.md#formatting-and-links)
editorReservesFormattingShortcutButNotOrdinaryCopy | tests/MessageTextEditWidgetTest.cpp | D+A | base | partial | core/src/markup.rs and [formatting checks](docs/checks/composer.md#formatting-and-links)
prefixOnFirstBlankLineDoesNotSkipIt | tests/MessageTextEditWidgetTest.cpp | D+A | base | partial | core/src/markup.rs and [formatting checks](docs/checks/composer.md#formatting-and-links)
markdownBlockHelpersPrefixSelectedLines | tests/MessageTextEditWidgetTest.cpp | D+A | base | partial | core/src/markup.rs and [formatting checks](docs/checks/composer.md#formatting-and-links)
fencedCodeHelperWrapsRawMarkdown | tests/MessageTextEditWidgetTest.cpp | D+A | base | partial | core/src/markup.rs and [formatting checks](docs/checks/composer.md#formatting-and-links)
postLimitCountsUnicodeCodePoints | tests/MessageTextEditWidgetTest.cpp | D+A | base | partial | core/src/capabilities.rs tests
pastedUrlWrapsSelectedLabel | tests/MessageTextEditWidgetTest.cpp | D+A | base | partial | [Rich paste](docs/checks/composer.md#paste), scripts/check-rich-paste
multilinePasteContinuesMarkdownQuote | tests/MessageTextEditWidgetTest.cpp | D+A | base | partial | [Rich paste](docs/checks/composer.md#paste), scripts/check-rich-paste
growsAndShrinksWithExplicitLines | tests/MessageTextEditWidgetTest.cpp | D+A | base | partial | [Linux composer](docs/checks/composer.md)
capsGrowthAtMaximumComposerHeight | tests/MessageTextEditWidgetTest.cpp | D+A | base | open | —
submitShortcutFollowsLiveOption | tests/MessageTextEditWidgetTest.cpp | D+A | base | partial | [Linux composer](docs/checks/composer.md)
formattingShortcutsChangeVisibilityWithoutChangingPin | tests/MessageTextEditWidgetTest.cpp | D+A | base | partial | [Linux composer](docs/checks/composer.md)
completesAtMentionWithoutReplacingSurroundingMessage | tests/MessageTextEditWidgetTest.cpp | D+A | base | partial | scripts/check-compose and core/src/completion.rs
completionStaysHiddenWhileBackspaceRepeats | tests/MessageTextEditWidgetTest.cpp | D+A | base | open | —
completionQueryChangesAreDeduplicatedAndCancelled | tests/MessageTextEditWidgetTest.cpp | D+A | base | partial | scripts/check-compose and core/src/completion.rs
append | tests/MobileTimelineTest.cpp | A | base | deferred | Android deferred, 2026-12-17
removingAttachmentPreservesInlineImageIdentity | tests/MobileTimelineTest.cpp | A | base | deferred | Android deferred, 2026-12-17
ktalkMeetingPayload | tests/MobileTimelineTest.cpp | A | base | deferred | Android deferred, 2026-12-17
reactionPayloadKeepsWireIdentity | tests/MobileTimelineTest.cpp | A | base | deferred | Android deferred, 2026-12-17
loginHintsFollowServerCapabilities | tests/MobileTimelineTest.cpp | A | base | deferred | Android deferred, 2026-12-17
plaintextAttachmentRejectsBinary | tests/MobileTimelineTest.cpp | A | base | deferred | Android deferred, 2026-12-17
hiddenThreadReplyRetainsReactions | tests/MobileTimelineTest.cpp | A | base | deferred | Android deferred, 2026-12-17
structuredPreviewsRespectAuthorizedMetadata | tests/MobileTimelineTest.cpp | A | base | deferred | Android deferred, 2026-12-17
filePayloadPreservesAudioAndBinaryAttachments | tests/MobileTimelineTest.cpp | A | base | deferred | Android deferred, 2026-12-17
mixedMediaKeepsOrder | tests/MobileTimelineTest.cpp | A | base | deferred | Android deferred, 2026-12-17
selectionSweepUsesMeasuredResidentIdentity | tests/MobileTimelineTest.cpp | A | base | deferred | Android deferred, 2026-12-17
randomThumbSeekSupersedesOutstandingDemand | tests/MobileTimelineTest.cpp | A | base | deferred | Android deferred, 2026-12-17
boundedTailAndStickyMeasurement | tests/MobileTimelineTest.cpp | A | base | deferred | Android deferred, 2026-12-17
unreadEdgeUsesServerCountAndMeasuredRows_data | tests/MobileTimelineTest.cpp | A | base | deferred | Android deferred, 2026-12-17
unreadEdgeUsesServerCountAndMeasuredRows | tests/MobileTimelineTest.cpp | A | base | deferred | Android deferred, 2026-12-17
readTailRequiresResidentMeasuredLowerEdge | tests/MobileTimelineTest.cpp | A | base | deferred | Android deferred, 2026-12-17
unresolvedBookmarkDoesNotMaterializeOrRequestTheTail | tests/MobileTimelineTest.cpp | A | base | deferred | Android deferred, 2026-12-17
semanticViewportBookmarkSuppressesIncidentalReads | tests/MobileTimelineTest.cpp | A | base | deferred | Android deferred, 2026-12-17
pendingMeasurementsAvoidObsoletePrefetch | tests/MobileTimelineTest.cpp | A | base | deferred | Android deferred, 2026-12-17
restoredMeasuredTailKeepsStickyIntent | tests/MobileTimelineTest.cpp | A | base | deferred | Android deferred, 2026-12-17
semanticViewportLockSurvivesLaterReflow | tests/MobileTimelineTest.cpp | A | base | deferred | Android deferred, 2026-12-17
compatibilityEarlierRequestsDoNotStickAfterCompletion | tests/MobileTimelineTest.cpp | A | base | deferred | Android deferred, 2026-12-17
failedDemandDoesNotSpin | tests/MobileTimelineTest.cpp | A | base | deferred | Android deferred, 2026-12-17
parsesThreadUpdatedPayload | tests/MultipleChannelsViewedEventTest.cpp | D+A | base | open | —
parsesThreadFollowChangedPayload | tests/MultipleChannelsViewedEventTest.cpp | D+A | base | open | —
parsesThreadReadChangedPayloads | tests/MultipleChannelsViewedEventTest.cpp | D+A | base | open | —
parsesAuthoritativeChannelTimes | tests/MultipleChannelsViewedEventTest.cpp | D+A | base | open | —
newerRequestSupersedesOlderCallback | tests/NavigationRequestGateTest.cpp | D+A | base | open | —
recognizesMattermostWebRoutes | tests/NavigationRequestGateTest.cpp | D+A | base | open | —
buildsCanonicalConversationPaths | tests/NavigationRequestGateTest.cpp | D+A | base | open | —
requiresExactMattermostOrigin | tests/NavigationRequestGateTest.cpp | D+A | base | open | —
respectsMattermostBasePath | tests/NavigationRequestGateTest.cpp | D+A | base | open | —
singleDestinationKeepsTabBarHidden | tests/NavigationTabsModelTest.cpp | D+A | base | pass | core/src/navigation/tests.rs
secondDestinationShowsTabBar | tests/NavigationTabsModelTest.cpp | D+A | base | pass | core/src/navigation/tests.rs
repeatedChannelDestinationIsIdempotent | tests/NavigationTabsModelTest.cpp | D+A | base | pass | core/src/navigation/tests.rs
replaceCannotCreateDuplicateDestination | tests/NavigationTabsModelTest.cpp | D+A | base | pass | core/src/navigation/tests.rs
pinnedDestinationCannotBeReplaced | tests/NavigationTabsModelTest.cpp | D+A | base | pass | core/src/navigation/tests.rs
pinnedDestinationStillAcceptsBookmarkUpdates | tests/NavigationTabsModelTest.cpp | D+A | base | pass | core/src/navigation/tests.rs
reusableChannelTabSkipsPinnedDestinations | tests/NavigationTabsModelTest.cpp | D+A | base | pass | core/src/navigation/tests.rs
threadDestinationIsDeduplicatedAndBookmarkUpdated | tests/NavigationTabsModelTest.cpp | D+A | base | partial | [Conversation tabs](docs/checks/navigation.md), scripts/check-tabs
cycledIndexWrapsAndHandlesInvalid | tests/NavigationTabsModelTest.cpp | D+A | base | pass | core/src/navigation/tests.rs
movingTabsKeepsSemanticTargetsAligned | tests/NavigationTabsModelTest.cpp | D+A | base | pass | core/src/navigation/tests.rs
collectionHistoryLocationsUseSemanticIdentity | tests/NavigationTabsModelTest.cpp | D+A | base | pass | core/src/navigation/tests.rs
historyIdentityIncludesAccountForChatsAndCollections | tests/NavigationTabsModelTest.cpp | D+A | base | partial | [Conversation tabs](docs/checks/navigation.md), scripts/check-tabs
widgetsUseTheSameLocationAsTheViewSession | tests/NavigationTabsModelTest.cpp | D+A | base | open | —
appliesOfficialDesktopProfile | tests/NetworkRequestTest.cpp | D+A | base | pass | [Transport](docs/checks/transport.md), core/src/transport/tests.rs, scripts/check-desktop-chat
externalImageTransportRespectsServerModeAndCredentialBoundary | tests/NetworkRequestTest.cpp | D+A | base | partial | [Transport](docs/checks/transport.md), core/src/transport/tests.rs, scripts/check-desktop-chat
callsPluginRequestUsesServerRootNotApiV4 | tests/NetworkRequestTest.cpp | D+A | base | deferred | Scope decision, 2026-12-17
preservesEndpointSpecificHeaders | tests/NetworkRequestTest.cpp | D+A | base | partial | [Transport](docs/checks/transport.md), core/src/transport/tests.rs, scripts/check-desktop-chat
mirrorsSessionCookiesAndCsrf | tests/NetworkRequestTest.cpp | D+A | base | pass | [Transport](docs/checks/transport.md), core/src/transport/tests.rs, scripts/check-desktop-chat
isolatedSessionsNeverShareTokensOrCookies | tests/NetworkRequestTest.cpp | D+A | base | pass | [Transport](docs/checks/transport.md), core/src/transport/tests.rs, scripts/check-desktop-chat
perSessionLogoutAndOriginChecksRemainIsolated | tests/NetworkRequestTest.cpp | D+A | base | pass | [Transport](docs/checks/transport.md), core/src/transport/tests.rs, scripts/check-desktop-chat
perSessionCookieReplacementAndRemoval | tests/NetworkRequestTest.cpp | D+A | base | pass | [Transport](docs/checks/transport.md), core/src/transport/tests.rs, scripts/check-desktop-chat
accountCacheNamespaceIsStableAndScoped | tests/NetworkRequestTest.cpp | D+A | base | pass | [Private media cache](docs/checks/transport.md#private-media-cache), transport::tests::assets
unauthenticatedClientProfileDoesNotSynthesizeCredentials | tests/NetworkRequestTest.cpp | D+A | base | pass | [Transport](docs/checks/transport.md), core/src/transport/tests.rs, scripts/check-desktop-chat
neverLeaksSessionHeadersToAnotherOrigin | tests/NetworkRequestTest.cpp | D+A | base | pass | [Transport](docs/checks/transport.md), core/src/transport/tests.rs, scripts/check-desktop-chat
clickResolvesOnlyLatestServersPopup | tests/NotificationMessageOwnerTest.cpp | D+A | base | partial | [Desktop alerts](docs/checks/notifications.md), scripts/check-notifications
destroyedSessionCannotLeaveActionableTarget | tests/NotificationMessageOwnerTest.cpp | D+A | base | partial | [Desktop alerts](docs/checks/notifications.md), scripts/check-notifications
closingAnAccountOrCallDoesNotClearAnotherAccountsPopup | tests/NotificationMessageOwnerTest.cpp | D+A | base | deferred | Scope decision, 2026-12-17
taskbarAttention_data | tests/NotificationPassiveFocusTest.cpp | D+A | base | partial | [Desktop alerts](docs/checks/notifications.md), scripts/check-notifications
taskbarAttention | tests/NotificationPassiveFocusTest.cpp | D+A | base | partial | [Desktop alerts](docs/checks/notifications.md), scripts/check-notifications
incomingNotificationsMustNotRequestWindowFocus | tests/NotificationPassiveFocusTest.cpp | D+A | base | partial | [Desktop alerts](docs/checks/notifications.md), scripts/check-notifications
userClickStillActivatesAndNavigates | tests/NotificationPassiveFocusTest.cpp | D+A | base | partial | [Desktop alerts](docs/checks/notifications.md), scripts/check-notifications
generatedTonesAndVolume | tests/NotificationSoundThemeTest.cpp | D+A | base | pass | [Sound tests](docs/checks/notifications.md#event-sounds)
rejectsInvalidAndSilentSounds | tests/NotificationSoundThemeTest.cpp | D+A | base | pass | [Sound tests](docs/checks/notifications.md#event-sounds)
appendGap | tests/OutboxPostSourceTest.cpp | D+A | base | open | —
removeFirstByRemap | tests/OutboxPostSourceTest.cpp | D+A | base | open | —
uploadStateTextIncludesMeasuredProgress | tests/OutboxPostSourceTest.cpp | D+A | base | pass | src/transfers/render.rs full_upload_still_waits_for_the_server, core/src/transfer.rs exact_progress_cancellation_and_commit_exclude_each_other, [Transfers](docs/checks/files.md)
startupRecoveryWaitsForDraftKeyWithoutLosingNewPendingPosts | tests/OutboxPostSourceTest.cpp | D+A | base | open | —
sharedComposerDraftIdentityAndTransientQuote | tests/OutboxPostSourceTest.cpp | D+A | base | partial | [quote recovery](docs/checks/composer.md), core/src/quote.rs
sharedComposerSubmissionConsumesOnlyAcceptedDraft | tests/OutboxPostSourceTest.cpp | D+A | base | partial | scripts/check-thread and core/src/storage.rs submission test
sharedEditSnapshotRetainsQuoteAndOriginalFiles | tests/OutboxPostSourceTest.cpp | D+A | base | partial | [quote recovery](docs/checks/composer.md), core/src/quote.rs
priorityMetadataIsCanonical | tests/OutboxPostSourceTest.cpp | D+A | base | pass | core/src/attention.rs priority_metadata_is_canonical
messageSubmissionSnapshotsQuoteAndMetadata | tests/OutboxPostSourceTest.cpp | D+A | base | partial | [quote recovery](docs/checks/composer.md), core/src/quote.rs, [priority and reminders](docs/checks/composer.md), core/src/attention.rs
generatedFilesSurviveHandoffAndAreRemovedOnDurableCancellation | tests/OutboxPostSourceTest.cpp | D+A | base | open | —
startupPruningPreservesEveryDurableReferenceAndUnknownFiles | tests/OutboxPostSourceTest.cpp | D+A | base | open | —
authoritativeRowsInsertBeforePendingTail | tests/OutboxPostSourceTest.cpp | D+A | base | open | —
sharedTimelineQueriesExcludeOptimisticRowsAndSparseBodies | tests/OutboxPostSourceTest.cpp | D+A | base | open | —
remapMovesPendingTailWithTheAuthoritativeCount | tests/OutboxPostSourceTest.cpp | D+A | base | open | —
confirmationIsOneReplacementNotInsertRemoveOrLayout | tests/OutboxPostSourceTest.cpp | D+A | base | open | —
stopsAutomaticDeliveryAfterThreeAuthoritativeMessages | tests/OutboxPostSourceTest.cpp | D+A | base | open | —
confirmedOwnPostEchoDoesNotAdvanceNextPending | tests/OutboxPostSourceTest.cpp | D+A | base | open | —
acceptsPreuploadedAttachmentOptimisticEntries | tests/OutboxPostSourceTest.cpp | D+A | base | partial | [Transfers](docs/checks/files.md), scripts/check-transfers and scripts/check-download
multiplePendingRowsKeepFifoPresentationOrder | tests/OutboxPostSourceTest.cpp | D+A | base | open | —
nativeScrollBarSubtreeKeepsPlatformScrollBars | tests/OverlayScrollBarManagerTest.cpp | D+A | base | open | —
existingOverlayTracksViewportPalette | tests/OverlayScrollBarManagerTest.cpp | D+A | base | open | —
edgeButtonsTrackPositionAndTriggerRealSliderActions | tests/OverlayScrollBarManagerTest.cpp | D+A | base | open | —
customEndActionAndGenericBadgeDoNotChangeOrdinaryScrollAreas | tests/OverlayScrollBarManagerTest.cpp | D+A | base | open | —
edgeButtonGuardsInterceptTheSurroundingArea | tests/OverlayScrollBarManagerTest.cpp | D+A | base | open | —
edgeNavigationButtonsCanBeDisabledTogether | tests/OverlayScrollBarManagerTest.cpp | D+A | base | open | —
startActionCanBeDisabledWithoutAffectingEndAction | tests/OverlayScrollBarManagerTest.cpp | D+A | base | open | —
hoverStatusEmojiSharesSchedulerAndReleasesOnHide_data | tests/OwnStatusTest.cpp | D+A | base | open | —
hoverStatusEmojiSharesSchedulerAndReleasesOnHide | tests/OwnStatusTest.cpp | D+A | base | open | —
autoplayStatusEmojiResubscribesWhenParentRowScrollsBack | tests/OwnStatusTest.cpp | D+A | base | open | —
emojiOnlyAndEmptyStatusContent | tests/OwnStatusTest.cpp | D+A | base | partial | [Profile checks](docs/checks/profiles.md)
presetHistoryDeduplicationIsByText | tests/OwnStatusTest.cpp | D+A | base | open | —
cachedCustomStatusEmojiAndExpiration | tests/OwnStatusTest.cpp | D+A | base | partial | [Profile checks](docs/checks/profiles.md)
profileDisplaysCustomStatusAndTracksEdits | tests/OwnStatusTest.cpp | D+A | base | partial | [Profile checks](docs/checks/profiles.md)
statusEmojiPresentationSizes | tests/OwnStatusTest.cpp | D+A | base | open | —
presetStatusPopulatesEditor_data | tests/OwnStatusTest.cpp | D+A | base | partial | [Profile checks](docs/checks/profiles.md)
presetStatusPopulatesEditor | tests/OwnStatusTest.cpp | D+A | base | partial | [Profile checks](docs/checks/profiles.md)
recentStatusesAreSelectableAndRemovable | tests/OwnStatusTest.cpp | D+A | base | partial | [Profile checks](docs/checks/profiles.md)
inlineEmojiActionAndCompactScrollLayout | tests/OwnStatusTest.cpp | D+A | base | open | —
recentStatusesUseMattermostPreferences | tests/OwnStatusTest.cpp | D+A | base | partial | [Profile checks](docs/checks/profiles.md)
reconnectWithMultiplePendingReplies | tests/OwnStatusTest.cpp | D+A | base | open | —
canceledStatusMutationIsSilent_data | tests/OwnStatusTest.cpp | D+A | base | open | —
canceledStatusMutationIsSilent | tests/OwnStatusTest.cpp | D+A | base | open | —
statusEndpointsAndFailedUpdate | tests/OwnStatusTest.cpp | D+A | base | partial | [Profile checks](docs/checks/profiles.md)
supportsCallsProviderLifecycleAndMediaIndependentAbi | tests/PluginHostTest.cpp | D+A | base | deferred | Scope decision, 2026-12-17
optionalVisibilityHostIsInjectedBeforeEnable | tests/PluginHostTest.cpp | D+A | base | deferred | Scope decision, 2026-12-17
supportsEnableDisableAndReenableLifecycle | tests/PluginHostTest.cpp | D+A | base | deferred | Scope decision, 2026-12-17
savedAttachmentsOpenWithoutAnotherDownload_data | tests/PostAttachmentListCompactTest.cpp | D+A | base | open | —
savedAttachmentsOpenWithoutAnotherDownload | tests/PostAttachmentListCompactTest.cpp | D+A | base | open | —
savedFileLookupFallsBackToOlderValidCopy | tests/PostAttachmentListCompactTest.cpp | D+A | base | open | —
savedImageOpensInInternalViewer | tests/PostAttachmentListCompactTest.cpp | D+A | base | open | —
pendingImagesAreLocalAndUpdateIndependently | tests/PostAttachmentListCompactTest.cpp | D+A | base | open | —
multipleImagesRemainIndividualTiles | tests/PostAttachmentListCompactTest.cpp | D+A | base | open | —
fourAttachmentsUseCollapsedRowsWithoutPreviews | tests/PostAttachmentListCompactTest.cpp | D+A | base | open | —
savingAlreadyCachedMediaAvoidsNetwork | tests/PostAttachmentListCompactTest.cpp | D+A | base | open | —
inlineVideoResizesAttachmentListAndDestroysWithoutCallbacks | tests/PostAttachmentListCompactTest.cpp | D+A | base | partial | [Video playback](docs/checks/playback.md#video-and-other-codecs)
inlineAudioOnlyReservesArtworkSpaceWhenCoverExists | tests/PostAttachmentListCompactTest.cpp | D+A | base | partial | [Inline audio](docs/checks/playback.md)
detachedMediaPlayerSurvivesOriginalAttachmentDestruction | tests/PostAttachmentListCompactTest.cpp | D+A | base | open | —
videoAndAudioPreviewsStayLazyAndNonNative | tests/PostAttachmentListCompactTest.cpp | D+A | base | partial | [Inline audio](docs/checks/playback.md), [Video playback](docs/checks/playback.md#video-and-other-codecs)
threeFilesKeepExistingCards | tests/PostAttachmentListCompactTest.cpp | D+A | base | open | —
attachmentMetadataUsesConsistentTextLayout | tests/PostAttachmentListWidgetTest.cpp | D+A | base | open | —
attachmentSlotsNeverPaintHoverOrSelection | tests/PostAttachmentListWidgetTest.cpp | D+A | base | open | —
singleItemSizeHintIncludesOuterSpacing | tests/PostAttachmentListWidgetTest.cpp | D+A | base | open | —
multipleItemsIncludeOuterAndInterItemSpacing | tests/PostAttachmentListWidgetTest.cpp | D+A | base | open | —
sizeHintKeepsPreviewInsideViewport | tests/PostAttachmentListWidgetTest.cpp | D+A | base | open | —
compatibleConsecutivePostsContinueRun | tests/PostAuthorGroupingTest.cpp | D+A | base | partial | src/message.rs tests
fiveMinuteWindowMatchesOfficialClient | tests/PostAuthorGroupingTest.cpp | D+A | base | partial | src/message.rs tests
timestampPresentationMatchesMattermostContexts | tests/PostAuthorGroupingTest.cpp | D+A | base | open | —
fullTimestampContainsOnlyLocalDateAndTime | tests/PostAuthorGroupingTest.cpp | D+A | base | open | —
dateBoundaryUsesLocalCalendarAndIsResilientToSparseHistory | tests/PostAuthorGroupingTest.cpp | D+A | base | partial | src/message.rs tests
collectionUsesVisibleRegionalFullTimestamp | tests/PostAuthorGroupingTest.cpp | D+A | base | open | —
editMarkerTracksAuthoritativePostEdits | tests/PostAuthorGroupingTest.cpp | D+A | base | partial | src/message.rs, [edit conflict](docs/checks/edits.png)
dayDividerIsPresentationOnlyAndCanBeReclassified | tests/PostAuthorGroupingTest.cpp | D+A | base | open | —
unreadDividerIsOutsideBubbleAndIndependentOfDate | tests/PostAuthorGroupingTest.cpp | D+A | base | open | —
existingReactionCountFollowsPalette | tests/PostAuthorGroupingTest.cpp | D+A | base | partial | [Classic](docs/checks/classic.png) and [bubbles](docs/checks/bubble.png)
dateDividerCaptionFollowsLightAndDarkPalettes | tests/PostAuthorGroupingTest.cpp | D+A | base | open | —
meaningfulBoundariesBreakRun | tests/PostAuthorGroupingTest.cpp | D+A | base | partial | src/message.rs tests
authorUsesSameSizeAsConfiguredChatFont | tests/PostAuthorGroupingTest.cpp | D+A | base | partial | [Text and message layout](docs/checks/appearance.md#text-and-message-layout), scripts/check-typography
bubbleWidthSettingUpdatesExistingPost | tests/PostAuthorGroupingTest.cpp | D+A | base | partial | [Text and message layout](docs/checks/appearance.md#text-and-message-layout), scripts/check-typography
bubbleWithPortraitAttachmentUsesActualPreviewWidth | tests/PostAuthorGroupingTest.cpp | D+A | base | open | —
bubbleOppositeSideSettingMirrorsLayoutDirection | tests/PostAuthorGroupingTest.cpp | D+A | base | partial | [Text and message layout](docs/checks/appearance.md#text-and-message-layout), scripts/check-typography
bubblePollRetainsCompleteOptionText | tests/PostAuthorGroupingTest.cpp | D+A | base | open | —
receiptColorsContrastWithBubbleSurfaces | tests/PostAuthorGroupingTest.cpp | D+A | base | partial | core/src/appearance/tests.rs catalog, mappings and color contrast, [Server acceptance](docs/checks/composer.md#server-acceptance), core/src/delivery.rs, scripts/check-delivery
desktopChatThemePreservesExistingMessage | tests/PostAuthorGroupingTest.cpp | D+A | base | partial | [custom palettes](docs/checks/appearance.md#custom-palettes), scripts/check-palettes, [Server acceptance](docs/checks/composer.md#server-acceptance), core/src/delivery.rs, scripts/check-delivery, [Live theme checks](docs/checks/appearance.md#theme-verification), scripts/check-theme-editor, scripts/check-themed-mentions
bubblePendingUsesSameReceiptSlot | tests/PostAuthorGroupingTest.cpp | D+A | base | partial | [Server acceptance](docs/checks/composer.md#server-acceptance), core/src/delivery.rs, scripts/check-delivery
modernReadReceiptAndHoverClockShareGutter | tests/PostAuthorGroupingTest.cpp | D+A | receipt plugins | deferred | MatterLeast docs/following-attention-read-tracking.md, plugin exception
modernPendingDimmingDoesNotChangeRowHeight | tests/PostAuthorGroupingTest.cpp | D+A | base | partial | [Server acceptance](docs/checks/composer.md#server-acceptance), core/src/delivery.rs, scripts/check-delivery
avatarSpacingUsesLayoutInset | tests/PostAuthorGroupingTest.cpp | D+A | base | open | —
widgetCanMutateBetweenHeadAndContinuation | tests/PostAuthorGroupingTest.cpp | D+A | base | open | —
expandedQuickBarKeepsReactionButtonStableThroughClick | tests/PostAuthorGroupingTest.cpp | D+A | base | open | —
pinnedCollectionKeepsSnapshotAliveDuringRefresh | tests/PostAuthorGroupingTest.cpp | D+A | base | open | —
widgetKeepsSnapshotLeaseUntilDeferredDelete | tests/PostAuthorGroupingTest.cpp | D+A | base | open | —
dragOutOfPostSelectsMessages_data | tests/PostDragSelectionTest.cpp | D+A | base | open | —
dragOutOfPostSelectsMessages | tests/PostDragSelectionTest.cpp | D+A | base | open | —
textSelectionIsExclusiveWithinChatLog | tests/PostDragSelectionTest.cpp | D+A | base | open | —
laterPostsJoinSelectionOnEnter | tests/PostDragSelectionTest.cpp | D+A | base | open | —
draggingProfileCloseDoesNotSelectPosts | tests/PostDragSelectionTest.cpp | D+A | base | open | —
draggingCodeBlockScrollbarDoesNotSelectPosts | tests/PostDragSelectionTest.cpp | D+A | base | open | —
defaultClickDoesNotStealTextSelectionOrControls | tests/PostDragSelectionTest.cpp | D+A | base | open | —
bubbleDefaultClickIsLimitedToTheBody | tests/PostDragSelectionTest.cpp | D+A | base | open | —
clickOnImageStillOpensPreview | tests/PostDragSelectionTest.cpp | D+A | base | partial | [Gallery](docs/checks/files.md#image-gallery), src/gallery/grid.rs, scripts/check-gallery
routineMembershipTypesAreHidden_data | tests/PostFilterPolicyTest.cpp | D+A | base | open | —
routineMembershipTypesAreHidden | tests/PostFilterPolicyTest.cpp | D+A | base | open | —
currentUserMembershipEventsRemainVisible_data | tests/PostFilterPolicyTest.cpp | D+A | base | open | —
currentUserMembershipEventsRemainVisible | tests/PostFilterPolicyTest.cpp | D+A | base | open | —
meaningfulSystemPostsRemainVisible | tests/PostFilterPolicyTest.cpp | D+A | base | open | —
permissionBoundary_data | tests/PostForwardPolicyTest.cpp | D+A | base | pass | core/src/forward.rs tests matching PostForwardPolicyTest
permissionBoundary | tests/PostForwardPolicyTest.cpp | D+A | base | pass | core/src/forward.rs tests matching PostForwardPolicyTest
canonicalPermalinkMatchesServerRecognizer | tests/PostForwardPolicyTest.cpp | D+A | base | pass | core/src/revise.rs, core/src/forward.rs tests matching PostForwardPolicyTest
serverAuthorizedPreviewHidesOnlyItsOwnPermalink | tests/PostForwardPolicyTest.cpp | D+A | base | pass | core/src/permalink.rs, scripts/check-forward
incomingStandaloneForwardMetadata | tests/PostForwardPolicyTest.cpp | D+A | base | pass | core/src/forward.rs tests matching PostForwardPolicyTest
standaloneCopyPayload | tests/PostForwardPolicyTest.cpp | D+A | base | pass | core/src/forward.rs tests matching PostForwardPolicyTest
forwardingPayload | tests/PostForwardPolicyTest.cpp | D+A | base | pass | core/src/forward.rs tests matching PostForwardPolicyTest
imageSaveUsesSharedAuthenticatedStreamingPath | tests/PostImageContextMenuTest.cpp | D+A | base | open | —
attachedImageOffersCopyOfOriginal | tests/PostImageContextMenuTest.cpp | D+A | base | open | —
videoContextMenuUsesPostAttachmentSaveAction | tests/PostImageContextMenuTest.cpp | D+A | base | partial | [Video playback](docs/checks/playback.md#video-and-other-codecs)
messageTextDoesNotOfferCopyImage | tests/PostImageContextMenuTest.cpp | D+A | base | open | —
inlineMarkdownImageOffersCopyOfOriginal | tests/PostImageContextMenuTest.cpp | D+A | base | open | —
assemblesChronologicalWindow | tests/PostNavigationWindowTest.cpp | D+A | base | open | —
removesCursorAndTargetOverlap | tests/PostNavigationWindowTest.cpp | D+A | base | open | —
fillsPinnedWindowWhenOnlyTwoNewerPostsExist | tests/PostNavigationWindowTest.cpp | D+A | base | open | —
rejectsEmptyTarget | tests/PostNavigationWindowTest.cpp | D+A | base | open | —
cursorTimestampDoesNotRequireResidentBody | tests/PostPageCursorMetadataTest.cpp | D+A | base | open | —
floatingToolbarStaysVisibleWhenPointerReturnsToItsPost | tests/PostReactionInteractionTest.cpp | D+A | base | open | —
floatingToolbarRecoversFromLostLeave | tests/PostReactionInteractionTest.cpp | D+A | base | open | —
oneFloatingToolbarFollowsTheHoveredPost | tests/PostReactionInteractionTest.cpp | D+A | base | open | —
floatingToolbarAndPostHoverFollowApplicationPaletteWithoutRecreation | tests/PostReactionInteractionTest.cpp | D+A | base | open | —
reactionCountTracksInheritedChatFont | tests/PostReactionInteractionTest.cpp | D+A | base | open | —
reactionEventsAreIdempotentAndUseUserIds | tests/PostReactionInteractionTest.cpp | D+A | base | partial | timeline::tests::reconnect_removes_holes_and_preserves_live_mutations
serverEmojiNameRemainsReactionIdentity | tests/PostReactionInteractionTest.cpp | D+A | base | open | —
customReactionSurvivesUntilEmojiRegistration | tests/PostReactionInteractionTest.cpp | D+A | base | partial | [Inline, code and reaction](docs/checks/emoji-custom.png)
largeCustomReactionUsesSmoothedImageSource | tests/PostReactionInteractionTest.cpp | D+A | base | open | —
customReactionCanBeRemovedBeforeRegistration | tests/PostReactionInteractionTest.cpp | D+A | base | open | —
liveReactionUpdateCommitsPostGeometry | tests/PostReactionInteractionTest.cpp | D+A | base | open | —
secondChipIsOneClickableHitTarget | tests/PostReactionInteractionTest.cpp | D+A | base | open | —
forwardAndBackwardRangesAreInclusive | tests/PostSelectionPolicyTest.cpp | D+A | base | open | —
movingBackTowardAnchorShrinksSelection | tests/PostSelectionPolicyTest.cpp | D+A | base | open | —
clearingLastCheckboxExitsMode | tests/PostSelectionPolicyTest.cpp | D+A | base | open | —
authoritativeSourceTraversesAllPresentationLayers | tests/PostSourceDecoratorChainTest.cpp | D+A | base | open | —
malformedCycleCannotLoopForever | tests/PostSourceDecoratorChainTest.cpp | D+A | base | open | —
attachesOnlyDemandFullyCoveredByInflightResponse | tests/PostSourceRequestGateTest.cpp | D+A | base | open | —
hiddenMembershipShrinkDoesNotSwallowOlderPage | tests/PostSourceRequestGateTest.cpp | D+A | base | open | —
distantDemandCanBypassInflightRequest | tests/PostSourceRequestGateTest.cpp | D+A | base | open | —
structuralRemapInvalidatesCoverageButRetainsWaiters | tests/PostSourceRequestGateTest.cpp | D+A | base | open | —
finishReleasesWaitersAndResetsState | tests/PostSourceRequestGateTest.cpp | D+A | base | open | —
pathAndCrtCapabilityMatchMattermostApi | tests/PostUnreadRequestTest.cpp | D+A | base | open | —
centersWhenBothSidesAreAvailable | tests/PostWindowSelectionTest.cpp | D+A | base | open | —
spillsUnusedNewestQuotaIntoOlderSide | tests/PostWindowSelectionTest.cpp | D+A | base | open | —
spillsUnusedOldestQuotaIntoNewerSide | tests/PostWindowSelectionTest.cpp | D+A | base | open | —
usesAllAvailablePostsWhenTimelineIsShort | tests/PostWindowSelectionTest.cpp | D+A | base | open | —
rejectsMissingTarget | tests/PostWindowSelectionTest.cpp | D+A | base | open | —
neverExceedsRequestedCount | tests/PostWindowSelectionTest.cpp | D+A | base | open | —
automaticWebSocketPresenceNeverOverridesManualStatus | tests/PresenceActivityPolicyTest.cpp | D+A | base | pass | core/src/signals.rs tests, [wire and UI checks](docs/checks/signals.md)
sendsOncePerMinuteWhileActive | tests/PresenceActivityPolicyTest.cpp | D+A | base | pass | core/src/signals.rs tests, [wire and UI checks](docs/checks/signals.md)
idleThresholdAndResume | tests/PresenceActivityPolicyTest.cpp | D+A | base | pass | core/src/signals.rs tests, [wire and UI checks](docs/checks/signals.md)
disconnectionAndReconnect | tests/PresenceActivityPolicyTest.cpp | D+A | base | pass | core/src/signals.rs tests, [wire and UI checks](docs/checks/signals.md)
unknownIdleDoesNotClaimUserIsOnline | tests/PresenceActivityPolicyTest.cpp | D+A | base | pass | core/src/signals.rs tests, [wire and UI checks](docs/checks/signals.md)
compositorWatchRequiresFreshEvidence | tests/PresenceActivityPolicyTest.cpp | D+A | base | pass | src/idle/wayland.rs and core/src/signals.rs tests
compositorActivityDoesNotRequireApplicationInput | tests/PresenceActivityPolicyTest.cpp | D+A | base | pass | src/idle/wayland.rs and core/src/signals.rs tests
monotonicClockDiscontinuityRecovers | tests/PresenceActivityPolicyTest.cpp | D+A | base | pass | src/idle/wayland.rs and core/src/signals.rs tests
sharedBusyAnimationRunsOnlyWhileRequested | tests/PresenceAvatarLabelTest.cpp | D+A | base | open | —
connectionIndicatorIsVisibleBeforeAvatarLoads | tests/PresenceAvatarLabelTest.cpp | D+A | base | open | —
connectionIndicatorAnimatesAndRestoresPresence | tests/PresenceAvatarLabelTest.cpp | D+A | base | open | —
clickingReconnectReversesOnlyItsSpinner | tests/PresenceAvatarLabelTest.cpp | D+A | base | open | —
reconnectRequestComesFromConnectionBadge | tests/PresenceAvatarLabelTest.cpp | D+A | base | open | —
requestUsesExplicitPageSize | tests/PublicChannelPagingTest.cpp | D+A | base | partial | [Channel browser](docs/checks/discovery.md), scripts/check-discovery, core/src/discover
fullPageExposesOneProvisionalPageOnly | tests/PublicChannelPagingTest.cpp | D+A | base | partial | [Channel browser](docs/checks/discovery.md), scripts/check-discovery, core/src/discover
shortPageProvesExactEnd | tests/PublicChannelPagingTest.cpp | D+A | base | partial | [Channel browser](docs/checks/discovery.md), scripts/check-discovery, core/src/discover
longQuoteCanExpandAndCollapseWithoutNavigating | tests/QuotedPostPreviewAttachmentLayoutTest.cpp | D+A | base | open | —
shortQuoteNeedsNoShowMoreAndReflowsWithWidth | tests/QuotedPostPreviewAttachmentLayoutTest.cpp | D+A | base | open | —
permalinkExcerptDoesNotScrollInternally | tests/QuotedPostPreviewAttachmentLayoutTest.cpp | D+A | base | open | —
permalinkBinaryFileUsesPreviewWidth | tests/QuotedPostPreviewAttachmentLayoutTest.cpp | D+A | base | open | —
buildsOfficialClientFallback | tests/QuotedReplyFormatTest.cpp | D+A | base | pass | core/src/quote.rs tests matching QuotedReplyFormatTest, scripts/check-quotes
stripsOnlyOurGeneratedFallback | tests/QuotedReplyFormatTest.cpp | D+A | base | pass | core/src/quote.rs tests matching QuotedReplyFormatTest, scripts/check-quotes
fallbackRequiresMatchingReplyIdentity | tests/QuotedReplyFormatTest.cpp | D+A | base | pass | core/src/quote.rs tests matching QuotedReplyFormatTest, scripts/check-quotes
partialSelectionPreservesLinesAndDraft | tests/QuotedReplyFormatTest.cpp | D+A | base | pass | core/src/quote.rs tests matching QuotedReplyFormatTest, scripts/check-quotes
compactsLongQuotedText | tests/QuotedReplyFormatTest.cpp | D+A | base | pass | core/src/quote.rs tests matching QuotedReplyFormatTest, scripts/check-quotes
soundEventPrecedenceAndServerEvidence | tests/RootNotificationPolicyTest.cpp | D+A | base | pass | core/src/alerts/tests.rs (calls deferred)
soundOverridesAndInheritance | tests/RootNotificationPolicyTest.cpp | D+A | base | pass | [Sound tests](docs/checks/notifications.md#event-sounds)
defaultsToMentionsOrFavorites | tests/RootNotificationPolicyTest.cpp | D+A | base | pass | core/src/alerts/tests.rs
policyMatrix_data | tests/RootNotificationPolicyTest.cpp | D+A | base | pass | core/src/alerts/tests.rs
policyMatrix | tests/RootNotificationPolicyTest.cpp | D+A | base | pass | core/src/alerts/tests.rs
followedThreadNotifications | tests/RootNotificationPolicyTest.cpp | D+A | base | pass | core/src/alerts/tests.rs
onlySuppressExactVisibleFocusedDestination | tests/RootNotificationPolicyTest.cpp | D+A | base | pass | src/accounts/alerts/policy.rs, scripts/check-notifications
verifiedCallRequiresCurrentMatchingUnansweredInvitation | tests/RootNotificationPolicyTest.cpp | D+A | base | deferred | Scope decision, 2026-12-17
directAndGroupMessagesUnchanged | tests/RootNotificationPolicyTest.cpp | D+A | base | pass | core/src/alerts/tests.rs
noServerStillHasTheMainWindowServersTab | tests/ServersWorkspacePageTest.cpp | D+A | base | partial | [Workspace editor](docs/checks/workspaces.md)
connectionProgressAppearsInsideServersTreeWithoutReset | tests/ServersWorkspacePageTest.cpp | D+A | base | partial | src/accounts/spaces/editor/view.rs, src/signin/server.rs connection_label, scripts/check-workspaces
addingServerSubmitsCredentialsWithoutOwningBackend | tests/ServersWorkspacePageTest.cpp | D+A | base | partial | [Workspace editor](docs/checks/workspaces.md)
packagedKeyringRoundTrip | tests/SessionTokenStoreKeyTest.cpp | D+A | base | partial | scripts/check-desktop-chat fresh process, scripts/check-appimage and scripts/check-servers
rootSlashDoesNotChangeStoredKey | tests/SessionTokenStoreKeyTest.cpp | D+A | base | pass | core/src/accounts.rs versioned_identity_and_migration and isolated local_conversation
differentAccountOrInstallationPathRemainsDistinct | tests/SessionTokenStoreKeyTest.cpp | D+A | base | pass | core/src/accounts.rs versioned_identity_and_migration and isolated local_conversation
teamProjectionPreservesOrderingSearchAndMergedMembership | tests/SidebarChannelMovePolicyTest.cpp | D+A | base | open | —
favoritesAreAValidMoveDestinationFromAnyConversation | tests/SidebarChannelMovePolicyTest.cpp | D+A | base | open | —
reordersBySemanticChannelIdentity | tests/SidebarChannelMovePolicyTest.cpp | D+A | base | open | —
reordersAfterTarget | tests/SidebarChannelMovePolicyTest.cpp | D+A | base | open | —
adjacentChannelBoundariesAreNoOps | tests/SidebarChannelMovePolicyTest.cpp | D+A | base | open | —
reordersCategoriesBeforeTarget | tests/SidebarChannelMovePolicyTest.cpp | D+A | base | open | —
reordersCategoriesAfterTarget | tests/SidebarChannelMovePolicyTest.cpp | D+A | base | open | —
adjacentCategoryBoundariesAreNoOps | tests/SidebarChannelMovePolicyTest.cpp | D+A | base | open | —
movesBetweenCategoriesWithoutDuplicates | tests/SidebarChannelMovePolicyTest.cpp | D+A | base | open | —
categoryHeaderDropAppends | tests/SidebarChannelMovePolicyTest.cpp | D+A | base | open | —
extractsDirectPeerPreferenceKey | tests/SidebarChannelMovePolicyTest.cpp | D+A | base | open | —
promotesRealtimeConversationWithoutDuplicates | tests/SidebarChannelMovePolicyTest.cpp | D+A | base | open | —
findsOldDmByPeerIdentity | tests/SidebarConversationSearchPolicyTest.cpp | D+A | base | open | —
findsOldGroupByDisplayName | tests/SidebarConversationSearchPolicyTest.cpp | D+A | base | open | —
filteredConversationsSortByLastPostWithStableTies | tests/SidebarConversationSearchPolicyTest.cpp | D+A | base | open | —
emptyFilterRestoresNormalRecentPolicy | tests/SidebarConversationSearchPolicyTest.cpp | D+A | base | open | —
noScrollingInViewportCenterOrOutsideSidebar | tests/SidebarDragScrollPolicyTest.cpp | D+A | base | open | —
scrollsRepeatedlyAtEdgesAndOutsideViewport | tests/SidebarDragScrollPolicyTest.cpp | D+A | base | open | —
wheelScrollRespectsPixelsAndNotches | tests/SidebarDragScrollPolicyTest.cpp | D+A | base | open | —
categoryDropProbeTracksScrollInContentPixels | tests/SidebarDragScrollPolicyTest.cpp | D+A | base | open | —
targetPositionIsClampedWhenCursorIsOutside | tests/SidebarDragScrollPolicyTest.cpp | D+A | base | open | —
invisibleMembershipEventDoesNotCreateUnread_data | tests/SidebarHiddenMembershipUnreadTest.cpp | D+A | base | open | —
invisibleMembershipEventDoesNotCreateUnread | tests/SidebarHiddenMembershipUnreadTest.cpp | D+A | base | open | —
membershipEventAboutCurrentUserIsStillVisible | tests/SidebarHiddenMembershipUnreadTest.cpp | D+A | base | open | —
readCheckpointFollowedByFullReadPreservesServerOrder | tests/SidebarHiddenMembershipUnreadTest.cpp | D+A | base | open | —
bulkReadReconcilesOnlyAcknowledgedAccountAndPreservesNewerActivity | tests/SidebarHiddenMembershipUnreadTest.cpp | D+A | base | partial | [Activity](docs/checks/activity.md), scripts/check-activity
postedMentionMetadataIsRecipientSpecific | tests/SidebarHiddenMembershipUnreadTest.cpp | D+A | base | open | —
unknownMentionCountDoesNotInventAttentionNavigation | tests/SidebarHiddenMembershipUnreadTest.cpp | D+A | base | open | —
mentionedChannelRemainsInUnreadProjectionWhileUnread | tests/SidebarHiddenMembershipUnreadTest.cpp | D+A | base | open | —
readDirectConversationsStaySortedByLastMessage | tests/SidebarHiddenMembershipUnreadTest.cpp | D+A | base | partial | [Conversation visibility](docs/checks/sidebar.md), scripts/check-direct and direct::tests
meaningfulSystemChangeIsNotSuppressed | tests/SidebarHiddenMembershipUnreadTest.cpp | D+A | base | open | —
hoverStartsOnlyInStatusEmojiRect | tests/SidebarItemDelegateTest.cpp | D+A | base | open | —
categoryUppercaseIsPresentationOnly | tests/SidebarItemDelegateTest.cpp | D+A | base | open | —
savedSearchIconUsesLivePaletteAndSelection | tests/SidebarItemDelegateTest.cpp | D+A | base | partial | [Search](docs/checks/search.md), scripts/check-search
channelOpacityMatchesMattermost | tests/SidebarItemDelegateTest.cpp | D+A | base | open | —
sidebarRowsShareHeightForNormalAndLargeFonts | tests/SidebarItemDelegateTest.cpp | D+A | base | partial | [Text and message layout](docs/checks/appearance.md#text-and-message-layout), scripts/check-typography
ignoresPresenceForNonUserRows | tests/SidebarItemDelegateTest.cpp | D+A | base | open | —
unreadRoleMakesConversationVisuallyBold | tests/SidebarItemDelegateTest.cpp | D+A | base | open | —
dragGapParticipatesInRowGeometry | tests/SidebarItemDelegateTest.cpp | D+A | base | open | —
sourceCollapseAndExternalGapConserveExtent | tests/SidebarItemDelegateTest.cpp | D+A | base | open | —
adjacentPlaceholderPreservesCombinedExtent | tests/SidebarItemDelegateTest.cpp | D+A | base | open | —
rendersPresenceForDirectMessage | tests/SidebarItemDelegateTest.cpp | D+A | base | open | —
rendersVirtualDestinationAsConversationRow | tests/SidebarItemDelegateTest.cpp | D+A | base | open | —
rendersVirtualDirectDestinationWithSamePresenceChrome | tests/SidebarItemDelegateTest.cpp | D+A | base | open | —
sharedCategoryDefaultsAndRestrictions | tests/SidebarManualOrderTest.cpp | D+A | base | open | —
alphaToManualPreservesDisplayedOrder | tests/SidebarManualOrderTest.cpp | D+A | base | open | —
semanticMovePreservesHiddenMembershipAndSorting | tests/SidebarManualOrderTest.cpp | D+A | base | open | —
dragInSortedCategoryUsesVisualAnchor | tests/SidebarManualOrderTest.cpp | D+A | base | open | —
invisibleMembersArePreserved | tests/SidebarManualOrderTest.cpp | D+A | base | open | —
newlyCreatedCategoryAppearsImmediatelyAboveMenuCategory | tests/SidebarManualOrderTest.cpp | D+A | base | open | —
categoryInsertionPreservesAllExistingPositionsAndMembership | tests/SidebarManualOrderTest.cpp | D+A | base | partial | [Sidebar checks](docs/checks/sidebar.md)
unknownAndDuplicateVisibleIdsCannotCorruptMembership | tests/SidebarManualOrderTest.cpp | D+A | base | open | —
flatSearchRemainsAppliedDuringIncrementalChanges | tests/SidebarRightClickTest.cpp | D+A | base | open | —
unreadCategoryToggleKeepsThePhysicalBranchExpanded_data | tests/SidebarRightClickTest.cpp | D+A | base | open | —
unreadCategoryToggleKeepsThePhysicalBranchExpanded | tests/SidebarRightClickTest.cpp | D+A | base | open | —
rightClickDoesNotSelectOrOpenAnotherConversation | tests/SidebarRightClickTest.cpp | D+A | base | partial | [Conversation tabs](docs/checks/navigation.md), scripts/check-tabs
mergedActivityReplaysRefreshDuringCountNotification | tests/SidebarRightClickTest.cpp | D+A | base | open | —
contextMenuStillTargetsPointedFollowingRow | tests/SidebarRightClickTest.cpp | D+A | base | open | —
teamRowsAreBornScopedAndKeepIdentityOnRename | tests/SidebarTreeModelTest.cpp | D+A | base | open | —
deferredSidebarChangesCoalesceByAccountAndKeepNavigationOrder | tests/SidebarTreeModelTest.cpp | D+A | base | open | —
flatQueuePreservesIndexesOnReorderAndRetiresMissingRows | tests/SidebarTreeModelTest.cpp | D+A | base | open | —
occurrenceIndexesFollowIdentityAndLifetime | tests/SidebarTreeModelTest.cpp | D+A | base | open | —
accountGroupingAndMergedConversationsKeepStableOccurrences | tests/SidebarTreeModelTest.cpp | D+A | base | partial | [Combined sidebar](docs/checks/workspaces.md#combined-sidebar)
mergedProjectionPreservesFavoriteAndCustomConversations | tests/SidebarTreeModelTest.cpp | D+A | base | pass | core/src/workspaces/tests.rs and scripts/check-combined
teamProjectionReconcilesTheActualHeadlessTree | tests/SidebarTreeModelTest.cpp | D+A | base | open | —
incrementalMovesKeepIndexesAndRoles | tests/SidebarTreeModelTest.cpp | D+A | base | open | —
hiddenUntilAnUpdateIsFound | tests/SidebarUpdateBannerTest.cpp | D+A | base | open | —
downloadingRemainsClickableAndShowsProgress | tests/SidebarUpdateBannerTest.cpp | D+A | base | open | —
failedUpdateRemainsRetryable | tests/SidebarUpdateBannerTest.cpp | D+A | base | open | —
wordsAreUnicodeAndKeepOffsets | tests/SpellCheckTest.cpp | D+A | base | partial | [Spelling](docs/checks/spelling.md), scripts/check-spelling
ignoresMarkdownCodeUrlsAndMentions | tests/SpellCheckTest.cpp | D+A | base | partial | [Spelling](docs/checks/spelling.md), scripts/check-spelling
fencedCodeHasNoFormatting | tests/SpellCheckTest.cpp | D+A | base | partial | [Spelling](docs/checks/spelling.md), scripts/check-spelling
narrowingTabsKeepsServersReachable | tests/TeamToolbarTest.cpp | D+A | base | open | —
mergedToolbarUsesExplicitAccountAndTeam | tests/TeamToolbarTest.cpp | D+A | base | partial | [Combined sidebar](docs/checks/workspaces.md#combined-sidebar)
teamButtonsSwitchAndPersistThroughExistingController | tests/TeamToolbarTest.cpp | D+A | base | open | —
manualSchemesHaveCoherentWidgetRoles | tests/ThemeIconWidgetsTest.cpp | D+A | base | partial | core/src/appearance/tests.rs catalog, mappings and color contrast, [appearance](docs/checks/appearance.md), scripts/check-appearance
systemModeSelectsMappedSchemeWithoutChangingManualModes | tests/ThemeIconWidgetsTest.cpp | D+A | base | partial | core/src/appearance/tests.rs catalog, mappings and color contrast, [appearance](docs/checks/appearance.md), scripts/check-appearance
namedSchemesHaveReadableChatColors | tests/ThemeIconWidgetsTest.cpp | D+A | base | partial | core/src/appearance/tests.rs catalog, mappings and color contrast
trayBadgePriorityAndChannelEligibility | tests/ThemeIconWidgetsTest.cpp | D+A | base | partial | [System tray](docs/checks/tray.md), scripts/check-tray
trayBadgesCutAnActualTransparentHalo | tests/ThemeIconWidgetsTest.cpp | D+A | base | partial | [System tray](docs/checks/tray.md), scripts/check-tray
trayBadgePainterKeepsLogicalGeometryAtHighDpi | tests/ThemeIconWidgetsTest.cpp | D+A | base | partial | [System tray](docs/checks/tray.md), scripts/check-tray
applicationTrayIconUsesOnlyOneBadge | tests/ThemeIconWidgetsTest.cpp | D+A | base | partial | [System tray](docs/checks/tray.md), scripts/check-tray
iconsRenderWithoutAnyImageformatPlugins | tests/ThemeIconWidgetsTest.cpp | D+A | base | open | —
unreadFilterUsesCompassSvgInsteadOfSystemFonts | tests/ThemeIconWidgetsTest.cpp | D+A | base | open | —
sidebarToolbarIconsUseSharedPaletteTinting | tests/ThemeIconWidgetsTest.cpp | D+A | base | partial | [Sidebar contrast](docs/checks/appearance.md#readability), src/theme/navigation.rs, scripts/check-themed-mentions
unreadFilterTintUsesToolbarPaletteNotStylesheetButtonPalette | tests/ThemeIconWidgetsTest.cpp | D+A | base | partial | [Sidebar contrast](docs/checks/appearance.md#readability), src/theme/navigation.rs, scripts/check-themed-mentions
symbolicIconTracksApplicationPalette | tests/ThemeIconWidgetsTest.cpp | D+A | base | open | —
markAllReadGlyphIsCompactAndHasDistinctEnabledState | tests/ThemeIconWidgetsTest.cpp | D+A | base | open | —
svgRasterCacheUsesFinalDeviceResolution | tests/ThemeIconWidgetsTest.cpp | D+A | base | open | —
narrowFormattingToolbarWrapsWithoutOverlap | tests/ThemeIconWidgetsTest.cpp | D+A | base | open | —
horizontalHandleOverlapsOnlyFollowingPane | tests/ThinSplitterTest.cpp | D+A | base | open | —
verticalHandleOverlapsOnlyFollowingPane | tests/ThinSplitterTest.cpp | D+A | base | open | —
handleRemainsDraggableAfterLayoutChanges_data | tests/ThinSplitterTest.cpp | D+A | base | open | —
handleRemainsDraggableAfterLayoutChanges | tests/ThinSplitterTest.cpp | D+A | base | open | —
separatorStaysVisibleInDarkTheme | tests/ThinSplitterTest.cpp | D+A | base | open | —
legacyHandleWidthStateCannotWidenLayoutHandle | tests/ThinSplitterTest.cpp | D+A | base | open | —
estimatedTargetBlocksMaterialization | tests/ThreadNavigationPlacementTest.cpp | D+A | base | open | —
repeatedLookupKeepsEstimatedTargetBlocked | tests/ThreadNavigationPlacementTest.cpp | D+A | base | open | —
differentExactIndexReleasesEstimatedTarget | tests/ThreadNavigationPlacementTest.cpp | D+A | base | open | —
sameExactIndexStillReleasesEstimatedTarget | tests/ThreadNavigationPlacementTest.cpp | D+A | base | open | —
unrelatedExactWindowKeepsEstimatedTargetBlocked | tests/ThreadNavigationPlacementTest.cpp | D+A | base | open | —
cachedProvisionalTargetRemainsMaterializable | tests/ThreadNavigationPlacementTest.cpp | D+A | base | open | —
matchingCachedTailReleasesEstimatedTarget | tests/ThreadNavigationPlacementTest.cpp | D+A | base | open | —
unrelatedCachedTailCannotUnlockEstimatedTarget | tests/ThreadNavigationPlacementTest.cpp | D+A | base | open | —
cachedTailCannotChangeEstimatedRank | tests/ThreadNavigationPlacementTest.cpp | D+A | base | open | —
cachedTailCannotPromoteAStaleOffsetAfterRepeatLookup | tests/ThreadNavigationPlacementTest.cpp | D+A | base | open | —
nonoverlappingCachedTailKeepsNavigationPending | tests/ThreadNavigationPlacementTest.cpp | D+A | base | open | —
cachedExistingProvisionalNeedsNoEstimateRelease | tests/ThreadNavigationPlacementTest.cpp | D+A | base | open | —
seekEstimateUsesNearestKnownAnchors | tests/ThreadNavigationPlacementTest.cpp | D+A | base | open | —
seekEstimateFallsBackToTimelineEdges | tests/ThreadNavigationPlacementTest.cpp | D+A | base | open | —
openingUsesAvailableSpace_data | tests/ThreadPaneLayoutTest.cpp | D+A | base | open | —
openingUsesAvailableSpace | tests/ThreadPaneLayoutTest.cpp | D+A | base | open | —
closingShrinksToOneComfortablePane | tests/ThreadPaneLayoutTest.cpp | D+A | base | open | —
fitsCurrentMonitorIncludingNegativeOrigin | tests/ThreadPaneLayoutTest.cpp | D+A | base | open | —
actualSpaceControlsSplit_data | tests/ThreadPaneWidthTest.cpp | D+A | base | open | —
actualSpaceControlsSplit | tests/ThreadPaneWidthTest.cpp | D+A | base | pass | core/src/navigation/tests.rs
constrainedWidgetMinimumIsBestEffort | tests/ThreadPaneWidthTest.cpp | D+A | base | open | —
restoreTarget | tests/ThreadPostSourceIntegrationTest.cpp | D+A | base | open | —
reconnectRefreshesThreadTailWithoutReopening | tests/ThreadPostSourceIntegrationTest.cpp | D+A | base | open | —
cursorDemandUsesExactRanks_data | tests/ThreadPostSourceIntegrationTest.cpp | D+A | base | open | —
cursorDemandUsesExactRanks | tests/ThreadPostSourceIntegrationTest.cpp | D+A | base | open | —
failureIsExplicitAndUserCanRetry_data | tests/ThreadPostSourceIntegrationTest.cpp | D+A | base | open | —
failureIsExplicitAndUserCanRetry | tests/ThreadPostSourceIntegrationTest.cpp | D+A | base | open | —
newestSeekSupersedesInFlightWork | tests/ThreadPostSourceIntegrationTest.cpp | D+A | base | open | —
nearTailScrollPrefersExactCursorOverNavigationIsland | tests/ThreadPostSourceIntegrationTest.cpp | D+A | base | open | —
permalinkCreatesBoundedIsland_data | tests/ThreadPostSourceIntegrationTest.cpp | D+A | base | open | —
permalinkCreatesBoundedIsland | tests/ThreadPostSourceIntegrationTest.cpp | D+A | base | open | —
exactSeekReconcilesIslandByIdentity | tests/ThreadPostSourceIntegrationTest.cpp | D+A | base | open | —
permalinkBoundaryProvesRank_data | tests/ThreadPostSourceIntegrationTest.cpp | D+A | base | open | —
permalinkBoundaryProvesRank | tests/ThreadPostSourceIntegrationTest.cpp | D+A | base | open | —
threadTombstoneDoesNotConsumeFollowingReplySlot | tests/ThreadPostSourceIntegrationTest.cpp | D+A | base | open | —
unplacedCachedTombstoneDoesNotReservePhantomSlot | tests/ThreadPostSourceIntegrationTest.cpp | D+A | base | open | —
mappedDeletedReplyKeepsItsVisibleSlot | tests/ThreadPostSourceIntegrationTest.cpp | D+A | base | open | —
serverSummaryCorrectsObsoleteCount | tests/ThreadPostSourceIntegrationTest.cpp | D+A | base | open | —
newestBoundaryOverlapRemovesInflatedPhantomTail | tests/ThreadPostSourceIntegrationTest.cpp | D+A | base | open | —
delayedWebSocketReplyCoveredBySnapshotNeedsExactRank | tests/ThreadPostSourceIntegrationTest.cpp | D+A | base | open | —
liveReplyAtInflatedTailReanchorsFromCompleteForwardCursor | tests/ThreadPostSourceIntegrationTest.cpp | D+A | base | open | —
navigationIslandNearInflatedLiveTailStillRecovers | tests/ThreadPostSourceIntegrationTest.cpp | D+A | base | open | —
tailBootstrapWithoutReliableSummary_data | tests/ThreadPostSourceIntegrationTest.cpp | D+A | base | open | —
tailBootstrapWithoutReliableSummary | tests/ThreadPostSourceIntegrationTest.cpp | D+A | base | open | —
emptyPageCannotEraseLogicalThread_data | tests/ThreadPostSourceIntegrationTest.cpp | D+A | base | open | —
emptyPageCannotEraseLogicalThread | tests/ThreadPostSourceIntegrationTest.cpp | D+A | base | open | —
boundedNetworkCost_data | tests/ThreadPostSourceIntegrationTest.cpp | D+A | base | open | —
boundedNetworkCost | tests/ThreadPostSourceIntegrationTest.cpp | D+A | base | open | —
ordinaryDemandSharesInFlightPage_data | tests/ThreadPostSourceIntegrationTest.cpp | D+A | base | open | —
ordinaryDemandSharesInFlightPage | tests/ThreadPostSourceIntegrationTest.cpp | D+A | base | open | —
seekDoesNotWaitForMergedScroll | tests/ThreadPostSourceIntegrationTest.cpp | D+A | base | open | —
evictionOwnsIdAcrossBodyDestruction | tests/ThreadPostSourceIntegrationTest.cpp | D+A | base | open | —
widgetShowsColdPermalinkWithoutOrdinalTraversal | tests/ThreadPostSourceIntegrationTest.cpp | D+A | base | open | —
coldScrollbarSeekIsBoundedInLargeThread | tests/ThreadPostSourceIntegrationTest.cpp | D+A | base | open | —
islandsMergeAndPromoteWithoutMovingViewport | tests/ThreadPostSourceIntegrationTest.cpp | D+A | base | open | —
widgetRandomSeeksMaterializeCorrectPosts | tests/ThreadPostSourceIntegrationTest.cpp | D+A | base | open | —
disabledDoesNotChangeNavigation | tests/ThreadSidebarContextPolicyTest.cpp | D+A | base | pass | core/src/navigation/tests.rs
switchesParentForChannelsAndDirectConversations | tests/ThreadSidebarContextPolicyTest.cpp | D+A | base | partial | [Thread pane](docs/checks/threads.md), scripts/check-dock
pinnedChannelNeverReceivesForeignThread | tests/ThreadSidebarContextPolicyTest.cpp | D+A | base | partial | [Thread pane](docs/checks/threads.md), scripts/check-dock
unpinnedCurrentChannelIsReusedBeforeCreatingTabs | tests/ThreadSidebarContextPolicyTest.cpp | D+A | base | open | —
pinnedActiveTabCanReuseAnotherUnpinnedTab | tests/ThreadSidebarContextPolicyTest.cpp | D+A | base | open | —
independentThreadTabsRemainIndependent | tests/ThreadSidebarContextPolicyTest.cpp | D+A | base | pass | core/src/navigation/tests.rs
sameChannelIdsOnDifferentAccountsAreNotTheSameConversation | tests/ThreadSidebarContextPolicyTest.cpp | D+A | base | open | —
unrelatedDockClosesOnlyWhenEnabled | tests/ThreadSidebarContextPolicyTest.cpp | D+A | base | pass | core/src/navigation/tests.rs
publicChannelDirectoryOwnsRangeAndSearchWithoutWidgets | tests/ThreadTabsIntegrationTest.cpp | D+A | base | partial | [Channel browser](docs/checks/discovery.md), scripts/check-discovery, core/src/discover
sharedPostActionsUseAccountStateAndWireIdentity | tests/ThreadTabsIntegrationTest.cpp | D+A | base | open | —
pollSubmissionIsConfirmedByServiceWithoutComposer | tests/ThreadTabsIntegrationTest.cpp | D+A | base | open | —
attachmentBatchReusesStagedUploadWithoutComposer | tests/ThreadTabsIntegrationTest.cpp | D+A | base | open | —
navigationServiceUsesOptionalPresentationBinding | tests/ThreadTabsIntegrationTest.cpp | D+A | base | open | —
retainedNavigationResolvesCachedChannelsWithoutBackend | tests/ThreadTabsIntegrationTest.cpp | D+A | base | open | —
profileHeaderCanChangeAccountsWithoutReplacingNavigation | tests/ThreadTabsIntegrationTest.cpp | D+A | base | open | —
accountDataLoadsWithoutWindowAndIsNotReloadedOnAttachment | tests/ThreadTabsIntegrationTest.cpp | D+A | base | open | —
backendlessWindowAttachesSessionWithoutRecreatingItsSurface | tests/ThreadTabsIntegrationTest.cpp | D+A | base | open | —
serverUnreadReplyCannotRedirectRootOnlyConversation | tests/ThreadTabsIntegrationTest.cpp | D+A | base | open | —
leavingMaterializedChannelDoesNotEmitTeardownRangeChanges | tests/ThreadTabsIntegrationTest.cpp | D+A | base | open | —
unreadChannelActivationUsesServerCursorBeforeSparseCachedTail | tests/ThreadTabsIntegrationTest.cpp | D+A | base | open | —
repositoryShutdownReleasesCallbackOwnedLeases | tests/ThreadTabsIntegrationTest.cpp | D+A | base | open | —
verifiedReplayUsesExistingAccountCatalog | tests/ThreadTabsIntegrationTest.cpp | D+A | base | open | —
lateAccountCatalogResponseDoesNotTouchReplacementTeam | tests/ThreadTabsIntegrationTest.cpp | D+A | base | open | —
droppingFilesOnComposerAddsAttachmentsInsteadOfText | tests/ThreadTabsIntegrationTest.cpp | D+A | base | open | —
sidebarAndComposerMenusHaveSymbolicIcons | tests/ThreadTabsIntegrationTest.cpp | D+A | base | open | —
sessionRestoresTabOrderDockAndDetachedWindow | tests/ThreadTabsIntegrationTest.cpp | D+A | base | partial | [Conversation tabs](docs/checks/navigation.md), scripts/check-tabs, [Detached threads](docs/checks/threads.md#detached-windows), scripts/check-detach
replacingDockDisposesOldThreadView_data | tests/ThreadTabsIntegrationTest.cpp | D+A | base | open | —
replacingDockDisposesOldThreadView | tests/ThreadTabsIntegrationTest.cpp | D+A | base | open | —
replacingDockRetainsConfirmedPartialThreadHistory | tests/ThreadTabsIntegrationTest.cpp | D+A | base | open | —
startupOnlyMaterializesSelectedTabAndVisibleDock | tests/ThreadTabsIntegrationTest.cpp | D+A | base | partial | [Conversation tabs](docs/checks/navigation.md), scripts/check-tabs, [Thread pane](docs/checks/threads.md), scripts/check-dock
coldChannelSessionRestoresPostRelativeViewport | tests/ThreadTabsIntegrationTest.cpp | D+A | base | open | —
sidebarSwitchAfterScrollingToNewestOverridesRestoredBookmark | tests/ThreadTabsIntegrationTest.cpp | D+A | base | open | —
semanticBookmarksSurviveRestartOnlyForOpenSurfaces | tests/ThreadTabsIntegrationTest.cpp | D+A | base | open | —
sessionDoesNotRestoreLegacyViewportBookmark | tests/ThreadTabsIntegrationTest.cpp | D+A | base | open | —
sessionDoesNotRestoreAnotherAccount | tests/ThreadTabsIntegrationTest.cpp | D+A | base | open | —
cachedRootAttentionTargetExcludesRepliesOwnPostsAndReadHistory | tests/ThreadTabsIntegrationTest.cpp | D+A | base | open | —
crtReplyMentionDoesNotMakeParentDmUnread | tests/ThreadTabsIntegrationTest.cpp | D+A | base | open | —
invalidCategorySnapshotKeepsCachedSidebar | tests/ThreadTabsIntegrationTest.cpp | D+A | base | open | —
sidebarDropTransactionsDoNotDependOnAWidget | tests/ThreadTabsIntegrationTest.cpp | D+A | base | open | —
failedThreadSnapshotDoesNotDiscardUnreadState | tests/ThreadTabsIntegrationTest.cpp | D+A | base | open | —
threadTabAttentionIsIndependentFromParentChannel | tests/ThreadTabsIntegrationTest.cpp | D+A | base | partial | scripts/check-thread on Linux, [Conversation tabs](docs/checks/navigation.md), scripts/check-tabs
dockedThreadCoexistsWithActiveThreadTab | tests/ThreadTabsIntegrationTest.cpp | D+A | base | partial | [Thread pane](docs/checks/threads.md), scripts/check-dock
scrollingUpFromLiveEdgeRestoresMeasuredPositionAfterTabSwitch | tests/ThreadTabsIntegrationTest.cpp | D+A | base | open | —
openingSecondTabPreservesOutgoingBookmark_data | tests/ThreadTabsIntegrationTest.cpp | D+A | base | open | —
openingSecondTabPreservesOutgoingBookmark | tests/ThreadTabsIntegrationTest.cpp | D+A | base | partial | [Conversation tabs](docs/checks/navigation.md), scripts/check-tabs
unpinnedContextualThreadReusesCurrentTab | tests/ThreadTabsIntegrationTest.cpp | D+A | base | open | —
contextualThreadsRouteAwayFromPinnedAndIndependentTabs | tests/ThreadTabsIntegrationTest.cpp | D+A | base | open | —
historyBackAndForwardHonorContextualThreadPane | tests/ThreadTabsIntegrationTest.cpp | D+A | base | partial | [Thread pane](docs/checks/threads.md), scripts/check-dock
backHistoryRestoresMeasuredPostCenter | tests/ThreadTabsIntegrationTest.cpp | D+A | base | open | —
coldThreadsOpenInSuccessiveTabs | tests/ThreadTabsIntegrationTest.cpp | D+A | base | open | —
missingRootFailureCanBeRetried | tests/ThreadTabsIntegrationTest.cpp | D+A | base | open | —
rootDeliveredByAnotherRequestResolvesSummary | tests/ThreadTabsIntegrationTest.cpp | D+A | base | open | —
unreadBoundaryResetsWhenThreadIsReentered | tests/ThreadTabsIntegrationTest.cpp | D+A | base | partial | [Thread checks](docs/checks/threads.md)
threadTimelineHasDaySeparatorsAndRetainsRelativeTimestamps | tests/ThreadTabsIntegrationTest.cpp | D+A | base | partial | src/message.rs tests
threadTimestampAppearanceSettingPersists | tests/ThreadTabsIntegrationTest.cpp | D+A | base | open | —
coldThreadSummaryPreservesNavigationIntent_data | tests/ThreadTabsIntegrationTest.cpp | D+A | base | open | —
coldThreadSummaryPreservesNavigationIntent | tests/ThreadTabsIntegrationTest.cpp | D+A | base | open | —
closingSourceDuringRootRetrievalIsSafe | tests/ThreadTabsIntegrationTest.cpp | D+A | base | open | —
accountNotificationsObserveOnlyRegisteredSessions | tests/ThreadTabsIntegrationTest.cpp | D+A | base | open | —
trayMonitorCountsAccountsOutsideCurrentQueue | tests/ThreadTabsIntegrationTest.cpp | D+A | base | partial | [System tray](docs/checks/tray.md), scripts/check-tray
consumedRootMentionKeepsOnlyReadSelection | tests/ThreadTabsIntegrationTest.cpp | D+A | base | open | —
queueProjectionsPreserveAccountQualifiedRows | tests/ThreadTabsIntegrationTest.cpp | D+A | base | open | —
permanentWindowOpensVisibleChatsFromSidebar_data | tests/ThreadTabsIntegrationTest.cpp | D+A | base | open | —
permanentWindowOpensVisibleChatsFromSidebar | tests/ThreadTabsIntegrationTest.cpp | D+A | base | open | —
acceptedGroupPostPromotesExistingAndHiddenConversations | tests/ThreadTabsIntegrationTest.cpp | D+A | base | partial | [Conversation visibility](docs/checks/sidebar.md), scripts/check-direct and direct::tests
restoringStoredGroupConversationDoesNotRequireCategoryAdmission | tests/ThreadTabsIntegrationTest.cpp | D+A | base | open | —
permanentWindowSurvivesAccountDetachAndViewSwitch | tests/ThreadTabsIntegrationTest.cpp | D+A | base | partial | [Combined sidebar](docs/checks/workspaces.md#combined-sidebar)
oneCentralSurfaceAdmitsTwoAccountsWithCollidingIds | tests/ThreadTabsIntegrationTest.cpp | D+A | base | open | —
detachedThreadsDoNotCrossAccountIdentity | tests/ThreadTabsIntegrationTest.cpp | D+A | base | partial | [Detached threads](docs/checks/threads.md#detached-windows), scripts/check-detach
rejectedAutoDeletingLoginDoesNotLeaveDanglingTrayTarget | tests/TrayWindowControllerTest.cpp | D+A | base | open | —
logoutCannotReactivateAnOldButStillAliveMainWindow | tests/TrayWindowControllerTest.cpp | D+A | base | partial | [System tray](docs/checks/tray.md), scripts/check-tray
preservesGeometryAcrossTrayToggleAndWindowClose | tests/TrayWindowControllerTest.cpp | D+A | base | partial | [System tray](docs/checks/tray.md), scripts/check-tray
toggleAStillAliveWindow | tests/TrayWindowControllerTest.cpp | D+A | base | partial | [System tray](docs/checks/tray.md), scripts/check-tray
acceptsSignedLibraryAndRejectsAlterations | tests/TrustedPluginLoadTest.cpp | D+A | base | deferred | Scope decision, 2026-12-17
tracksUsersAndContextsIndependently | tests/TypingActivityStateTest.cpp | D+A | base | pass | core/src/signals.rs tests, [wire and UI checks](docs/checks/signals.md)
postingOnlyRemovesMatchingUserAndThread | tests/TypingActivityStateTest.cpp | D+A | base | pass | core/src/signals.rs tests, [wire and UI checks](docs/checks/signals.md)
expiredEventDoesNotRemoveRefreshedUser | tests/TypingActivityStateTest.cpp | D+A | base | pass | core/src/signals.rs tests, [wire and UI checks](docs/checks/signals.md)
inactiveContextIsRemovedCompletely | tests/TypingActivityStateTest.cpp | D+A | base | pass | core/src/signals.rs tests, [wire and UI checks](docs/checks/signals.md)
defaultChannelPolicy | tests/UpdateTrustPolicyTest.cpp | D+A | base | open | —
endpointPolicy | tests/UpdateTrustPolicyTest.cpp | D+A | base | open | —
rejectUnauthenticatedManifest | tests/UpdateTrustPolicyTest.cpp | D+A | base | open | —
signedManifestAndTampering | tests/UpdateTrustPolicyTest.cpp | D+A | base | open | —
canonicalizesMention | tests/UserGroupEditorPolicyTest.cpp | D+A | base | open | —
suggestsMentionFromDisplayName | tests/UserGroupEditorPolicyTest.cpp | D+A | base | open | —
rejectsReservedAndInvalidMentions | tests/UserGroupEditorPolicyTest.cpp | D+A | base | open | —
creationRequiresAtLeastOneMember | tests/UserGroupEditorPolicyTest.cpp | D+A | base | open | —
existingGroupMayBecomeEmpty | tests/UserGroupEditorPolicyTest.cpp | D+A | base | open | —
customProfileFieldsRespectServerVisibilityAndOrder | tests/UserProfileRecoveryTest.cpp | D+A | base | open | —
encodedAvatarBudgetUsesLeastRecentlyDemandedPayload | tests/UserProfileRecoveryTest.cpp | D+A | base | open | —
avatarRequestsCoalesceAndIgnoreStaleReplies | tests/UserProfileRecoveryTest.cpp | D+A | base | open | —
usernameLookupCoalescesAndRespectsAccountScope | tests/UserProfileRecoveryTest.cpp | D+A | base | open | —
profileStartupDoesNotLoadAvatars | tests/UserProfileRecoveryTest.cpp | D+A | base | open | —
avatarServiceDestructionFencesAvatarReply | tests/UserProfileRecoveryTest.cpp | D+A | base | open | —
rejectedAvatarKeepsOldRevisionAndRetries | tests/UserProfileRecoveryTest.cpp | D+A | base | open | —
ownEmojiOnlyCustomStatusAppearsOnPostHeader | tests/UserProfileRecoveryTest.cpp | D+A | base | open | —
sharedComposerQuoteKeepsAccountAndChannelScope | tests/UserProfileRecoveryTest.cpp | D+A | base | partial | [quote recovery](docs/checks/composer.md), core/src/quote.rs
sharedProfileModelKeepsAccountAndObservationScope | tests/UserProfileRecoveryTest.cpp | D+A | base | open | —
profileDialogRebindsToReplacementSession | tests/UserProfileRecoveryTest.cpp | D+A | base | open | —
lateProfileUpdatesAlreadyVisibleAuthor | tests/UserProfileRecoveryTest.cpp | D+A | base | open | —
directChatSubscribesToLatePeerPresence | tests/UserProfileRecoveryTest.cpp | D+A | base | open | —
lateStatusResponseDoesNotOverrideRealtimePresence | tests/UserProfileRecoveryTest.cpp | D+A | base | open | —
dottedMentionsRemainClickableAfterBodyRebuild | tests/UserProfileRecoveryTest.cpp | D+A | base | open | —
temporaryProfileHttpFailureRetriesAndResolvesWaiter | tests/UserProfileRecoveryTest.cpp | D+A | base | open | —
rebuildClearsHiddenRowState | tests/UserSearchDialogTest.cpp | D+A | base | partial | [Direct and group chats](docs/checks/chats.md), scripts/check-chats, core/src/discover/chats
participantMatchingDoesNotOpenSupersetGroup | tests/UserSearchDialogTest.cpp | D+A | base | partial | [Direct and group chats](docs/checks/chats.md), scripts/check-chats, core/src/discover/chats
usernameMatchSurvivesFourthCharacter | tests/UserSearchDialogTest.cpp | D+A | base | partial | [Direct and group chats](docs/checks/chats.md), scripts/check-chats, core/src/discover/chats
serializedViewsSurviveRestartWithAccountQualifiedBookmarks | tests/ViewNavigationSessionTest.cpp | D+A | base | open | —
legacyMigrationImportsOnlyPinnedTabs | tests/ViewNavigationSessionTest.cpp | D+A | base | open | —
detachedWindowsSurviveNewFormatRoundTrip | tests/ViewNavigationSessionTest.cpp | D+A | base | pass | core/src/navigation/tests.rs
removingAccountPrunesDetachedWindowsWithoutModelReset | tests/ViewNavigationSessionTest.cpp | D+A | base | partial | [Detached threads](docs/checks/threads.md#detached-windows), scripts/check-detach
sameChannelIdFromTwoAccountsNeverCollides | tests/ViewNavigationSessionTest.cpp | D+A | base | open | —
separateViewsRetainIndependentHistoryAndPinnedTabs | tests/ViewNavigationSessionTest.cpp | D+A | base | pass | core/src/workspaces/tests.rs and core/src/storage/views.rs
historyIncludesCollectionsAndUsesAccountQualifiedLocations | tests/ViewNavigationSessionTest.cpp | D+A | base | partial | [Conversation tabs](docs/checks/navigation.md), scripts/check-tabs
bookmarkAndInvalidOperationDoNotRebuildModel | tests/ViewNavigationSessionTest.cpp | D+A | base | open | —
stateTransferKeepsAccountsDistinctAndUsesIncrementalSignals | tests/ViewNavigationSessionTest.cpp | D+A | base | open | —
parentReturnRetainsForwardAndMobileLocationsRoundTrip | tests/ViewNavigationSessionTest.cpp | D+A | base | open | —
ordinaryNavigationReusesOnlyUnpinnedChannelTabs | tests/ViewNavigationSessionTest.cpp | D+A | base | pass | core/src/navigation/tests.rs
tabReorderingKeepsActiveDestinationAndHistory | tests/ViewNavigationSessionTest.cpp | D+A | base | pass | core/src/navigation/tests.rs
changingViewMembershipPrunesOnlyExcludedAccountState | tests/ViewNavigationSessionTest.cpp | D+A | base | open | —
dockHistoryDoesNotChangeCentralTabAndBookmarksDoNotAddSteps | tests/ViewNavigationSessionTest.cpp | D+A | base | open | —
unchangedSnapshotDoesNotToggleActiveTab | tests/ViewNavigationSessionTest.cpp | D+A | base | open | —
dockPresentationSurvivesViewSnapshotTransfer | tests/ViewNavigationSessionTest.cpp | D+A | base | pass | core/src/navigation/tests.rs
rejectedSnapshotIsAtomic | tests/ViewNavigationSessionTest.cpp | D+A | base | open | —
historyIsBoundedWithoutEvictingActiveTab | tests/ViewNavigationSessionTest.cpp | D+A | base | pass | core/src/navigation/tests.rs
prepend | tests/VirtualListModelTest.cpp | D+A | base | open | —
thumbSeekRecentersAcrossResizeAndPrepend | tests/VirtualListModelTest.cpp | D+A | base | open | —
keepsResidentRowsAndDoesNotRebuildOnPixelMotion | tests/VirtualListModelTest.cpp | D+A | base | open | —
batchedMeasurementsAndStaleDelegateRevisions | tests/VirtualListModelTest.cpp | D+A | base | open | —
estimatedHeightPreservesMeasurementsAndTail | tests/VirtualListModelTest.cpp | D+A | base | open | —
onePixelAboveEndIsNotSticky | tests/VirtualListModelTest.cpp | D+A | base | open | —
genericProjectionPreservesResidentIdentity | tests/VirtualListModelTest.cpp | D+A | base | open | —
microphoneOnlyForEmptyComposer | tests/VoiceRecordingPolicyTest.cpp | D+A | base | pass | [Recording tests](docs/checks/playback.md#voice-messages)
fileSizeBound | tests/VoiceRecordingPolicyTest.cpp | D+A | base | pass | [Recording tests](docs/checks/playback.md#voice-messages)
recordingClockHasNoArbitraryDurationLimit | tests/VoiceRecordingPolicyTest.cpp | D+A | base | pass | [Recording tests](docs/checks/playback.md#voice-messages)
authenticatedHelloAndReplayAreRequired | tests/WebSocketContinuityTest.cpp | D+A | base | pass | [Live recovery](docs/checks/transport.md#live-connection-recovery), live::tests::handshake_replay_and_gap, loopback_resume_and_sequence_loss
rawEventsRespectResidencyAndSessionLifetime | tests/WebSocketPostedReplayTest.cpp | D+A | base | partial | live::tests::materialized_history_suppresses_replayed_alerts_in_only_one_session, timeline::tests::reconnect_removes_holes_and_preserves_live_mutations, scripts/check-network
materializedHistoryDoesNotBecomeNewPostOnReplay | tests/WebSocketPostedReplayTest.cpp | D+A | base | pass | live::tests::materialized_history_suppresses_replayed_alerts_in_only_one_session, fallback::tests
doesNotDownloadOwnNightlyBuild | tests/WindowsUpdateVersionPolicyTest.cpp | D+A | base | open | —
downloadsNewerNightly | tests/WindowsUpdateVersionPolicyTest.cpp | D+A | base | open | —
doesNotDowngradeNightly | tests/WindowsUpdateVersionPolicyTest.cpp | D+A | base | open | —
doesNotDowngradeNewerCiBuildToOlderNightly | tests/WindowsUpdateVersionPolicyTest.cpp | D+A | base | open | —
allowsFirstNightlyFromStable | tests/WindowsUpdateVersionPolicyTest.cpp | D+A | base | open | —
respectsNumericVersionForStableAndDowngrades | tests/WindowsUpdateVersionPolicyTest.cpp | D+A | base | open | —
storesTwoAccountsWithStableIds | tests/WorkspaceAccountCatalogTest.cpp | D+A | base | partial | [Workspace editor](docs/checks/workspaces.md)
newServerDoesNotImplicitlyJoinSelectedCombinedProfile | tests/WorkspaceAccountCatalogTest.cpp | D+A | base | pass | core/src/workspaces/tests.rs and scripts/check-workspaces
reauthenticationDoesNotDuplicateAccountOrDiscardViews | tests/WorkspaceAccountCatalogTest.cpp | D+A | base | partial | [Workspace editor](docs/checks/workspaces.md)
preservesLastGoodLayoutOnInvalidImport | tests/WorkspaceAccountCatalogTest.cpp | D+A | base | open | —
resolvesLegacyAccountWithoutChangingItsNavigationIdentity | tests/WorkspaceAccountCatalogTest.cpp | D+A | base | open | —
rejectsMalformedIdentityWithoutChangingLayout | tests/WorkspaceAccountCatalogTest.cpp | D+A | base | open | —
stagedTopologyEditing | tests/WorkspaceLayoutTest.cpp | D+A | base | pass | core/src/workspaces/tests.rs and core/src/storage/views.rs
savedSearchesRoundTripAndIsolation | tests/WorkspaceLayoutTest.cpp | D+A | base | pass | searches::tests::round_trip_and_isolation
serverBookmarkSnapshotsAndPendingWrites | tests/WorkspaceLayoutTest.cpp | D+A | base | partial | searches::tests::older_ack_and_snapshot_cannot_undo_delete, exercise
localOnlyBookmarksAreNotMigrated | tests/WorkspaceLayoutTest.cpp | D+A | base | open | —
uniqueServerAccountAndActiveProfile | tests/WorkspaceLayoutTest.cpp | D+A | base | open | —
viewSwitchKeepsAllProfileAccountsConnected | tests/WorkspaceLayoutTest.cpp | D+A | base | pass | core/src/workspaces/tests.rs and core/src/storage/views.rs
exclusiveProfileSwitchPlansDisconnectBeforeConnect | tests/WorkspaceLayoutTest.cpp | D+A | base | pass | core/src/workspaces/tests.rs and scripts/check-workspaces
overlappingViewsShareConnections | tests/WorkspaceLayoutTest.cpp | D+A | base | pass | core/src/workspaces/tests.rs and core/src/storage/views.rs
overlappingProfilesReuseSharedAccount | tests/WorkspaceLayoutTest.cpp | D+A | base | pass | core/src/workspaces/tests.rs and core/src/storage/views.rs
mergedDmSortingBelongsToTheViewNotIndividualAccounts | tests/WorkspaceLayoutTest.cpp | D+A | base | pass | core/src/workspaces/tests.rs and scripts/check-combined
stableIdsSurviveRenameAndRoundTrip | tests/WorkspaceLayoutTest.cpp | D+A | base | pass | core/src/workspaces/tests.rs and core/src/storage/views.rs
persistedAccountIdentityAndLegacyMigration | tests/WorkspaceLayoutTest.cpp | D+A | base | open | —
rejectsPartialDuplicateAndInvalidRemoteAccounts | tests/WorkspaceLayoutTest.cpp | D+A | base | open | —
badMembershipIsRejectedWithoutPartialActivation | tests/WorkspaceLayoutTest.cpp | D+A | base | pass | core/src/workspaces/tests.rs and core/src/storage/views.rs
invalidIdsAndUnknownViewsAreRejected | tests/WorkspaceLayoutTest.cpp | D+A | base | pass | core/src/workspaces/tests.rs and core/src/storage/views.rs
malformedOrFutureJsonIsRejected | tests/WorkspaceLayoutTest.cpp | D+A | base | pass | core/src/workspaces/tests.rs and core/src/storage/views.rs
hierarchyUsesStableViewOccurrences | tests/WorkspaceTreeModelTest.cpp | D+A | base | partial | [Workspace editor](docs/checks/workspaces.md)
oldSingletonSimultaneousIsDisplayedAsRootServer | tests/WorkspaceTreeModelTest.cpp | D+A | base | open | —
explicitGroupingAddsProfileHierarchyIncrementally | tests/WorkspaceTreeModelTest.cpp | D+A | base | open | —
oneServerStateUpdatesEveryOccurrenceWithoutReset | tests/WorkspaceTreeModelTest.cpp | D+A | base | open | —
switchingViewUpdatesOnlySelectedViewRoles | tests/WorkspaceTreeModelTest.cpp | D+A | base | partial | [Workspace editor](docs/checks/workspaces.md)
topologyRefreshChangesOnlyAffectedNodes | tests/WorkspaceTreeModelTest.cpp | D+A | base | open | —
representsUnloadedRangesAsGaps | tests/deprecated/PostTimelineTest.cpp | D+A | base | open | —
mapsPixelsAcrossLoadedAndEstimatedRows | tests/deprecated/PostTimelineTest.cpp | D+A | base | open | —
relocatesDuplicateIdsInsteadOfDuplicatingThem | tests/deprecated/PostTimelineTest.cpp | D+A | base | open | —
authoritativeWindowReplacesIndexCollision | tests/deprecated/PostTimelineTest.cpp | D+A | base | open | —
resizePreservingNewestMovesCapacityAtOldestEdge | tests/deprecated/PostTimelineTest.cpp | D+A | base | open | —
newestRelativeGapAnchorSurvivesOldestGrowth | tests/deprecated/PostTimelineTest.cpp | D+A | base | open | —
cursorPrependOverlapDoesNotMoveExistingRows | tests/deprecated/PostTimelineTest.cpp | D+A | base | open | —
cursorAppendOverlapDoesNotMoveExistingRows | tests/deprecated/PostTimelineTest.cpp | D+A | base | open | —
confirmedOldestBoundaryRemovesLeadingGap | tests/deprecated/PostTimelineTest.cpp | D+A | base | open | —
confirmedNewestBoundaryMovesUncertaintyBeforeLoadedSpan | tests/deprecated/PostTimelineTest.cpp | D+A | base | open | —
prefetchesWhenFiveLoadedRowsRemainBeforeGap | tests/deprecated/PostTimelineTest.cpp | D+A | base | open | —
knownBoundaryNeverRequestsNonexistentGap | tests/deprecated/PostTimelineTest.cpp | D+A | base | open | —
liveTailAppendKeepsExistingIndicesAndGapStable | tests/deprecated/PostTimelineTest.cpp | D+A | base | open | —
pruningKeepsNearestTwoHundredRowsAndVisibleCenter | tests/deprecated/PostTimelineTest.cpp | D+A | base | open | —
pruningSparseWindowsDropsFarthestMaterializationFirst | tests/deprecated/PostTimelineTest.cpp | D+A | base | open | —
normalizedThumbPositionMapsToLogicalIndex | tests/deprecated/PostTimelineTest.cpp | D+A | base | open | —
approximateSeekWindowNeverOverwritesLoadedSpan | tests/deprecated/PostTimelineTest.cpp | D+A | base | open | —
seekGenerationRejectsStaleResponses | tests/deprecated/PostTimelineTest.cpp | D+A | base | open | —
classifiesListItems | tests/deprecated/PostsListItemTest.cpp | D+A | base | open | —
gapCanBeGeometryOnly | tests/deprecated/PostsListItemTest.cpp | D+A | base | open | —
compositeRowTracksAsynchronousContentGrowth | tests/deprecated/ResizableListWidgetTest.cpp | D+A | base | open | —
contentGrowthKeepsBottomVisibleRowAnchored | tests/deprecated/ResizableListWidgetTest.cpp | D+A | base | open | —
externalViewportOwnerIsNotOverriddenByDeferredBaseRestore | tests/deprecated/ResizableListWidgetTest.cpp | D+A | base | open | —
externalViewportOwnerSeesCommittedDelayedRowGeometry | tests/deprecated/ResizableListWidgetTest.cpp | D+A | base | open | —
removedRowInvalidatesPendingResize | tests/deprecated/ResizableListWidgetTest.cpp | D+A | base | open | —
liveReplyKeepsExistingLogicalIndices | tests/deprecated/ThreadLiveTimelineTest.cpp | D+A | base | open | —
liveReplyCrossingBudgetPrunesOnlyRemoteRows | tests/deprecated/ThreadLiveTimelineTest.cpp | D+A | base | open | —
pruningNeverEvictsProtectedViewportMargin | tests/deprecated/ThreadLiveTimelineTest.cpp | D+A | base | open | —
pruningKeepsMeasuredGeometryStable | tests/deprecated/ThreadLiveTimelineTest.cpp | D+A | base | open | —
backendReplyCountDoesNotCreateSecondLiveSlot | tests/deprecated/ThreadLiveTimelineTest.cpp | D+A | base | open | —
rootCountAlreadyIncludesLiveReply | tests/deprecated/ThreadTimelinePolicyTest.cpp | D+A | base | open | —
liveSignalNeverAddsAnotherLogicalSlot | tests/deprecated/ThreadTimelinePolicyTest.cpp | D+A | base | open | —
duplicateLiveReplyDoesNotGrowTimeline | tests/deprecated/ThreadTimelinePolicyTest.cpp | D+A | base | open | —
shortPageConfirmsNewestBoundary | tests/deprecated/ThreadTimelinePolicyTest.cpp | D+A | base | open | —
compactInitialPageAlreadyContainsNewest | tests/deprecated/ThreadTimelinePolicyTest.cpp | D+A | base | open | —
tailWindowIsPinnedToNewestLogicalEdge | tests/deprecated/ThreadTimelinePolicyTest.cpp | D+A | base | open | —
scrollbarFractionMapsToStableLogicalIndex | tests/deprecated/TimelineSeekPolicyTest.cpp | D+A | base | open | —
loadedWindowMergesSeedAndEdges | tests/deprecated/TimelineSeekPolicyTest.cpp | D+A | base | open | —
viewportCoverageHasMinimumAndSafetyCap | tests/deprecated/TimelineSeekPolicyTest.cpp | D+A | base | open | —
newerThumbTargetInvalidatesOldTicket | tests/deprecated/TimelineSeekPolicyTest.cpp | D+A | base | open | —
stagedGrowthKeepsTargetBalanced | tests/deprecated/TimelineSeekPolicyTest.cpp | D+A | base | open | —
provenBoundaryRedirectsExpansionToOtherSide | tests/deprecated/TimelineSeekPolicyTest.cpp | D+A | base | open | —
expansionBudgetIsBounded | tests/deprecated/TimelineSeekPolicyTest.cpp | D+A | base | open | —
Russian Trusted Root CA and both issuing certificates enabled by default | certificates/matterleast-ruca-bundle.pem at d95cec87 | D | standard build | partial | [Certificate trust](docs/checks/transport.md#certificate-trust), core/src/tls/tests.rs, scripts/check-ca, packaging/verify-portable.py
Omit the bundled Russian Trusted CAs without disabling normal public trust | CMakeLists.txt MATTERLEAST_BUNDLE_RU_CA | D | custom build | partial | [Certificate trust](docs/checks/transport.md#certificate-trust), core/src/tls/tests.rs, scripts/check-ca, packaging/verify-portable.py
Add deployment CA certificates in PEM or DER and preserve native roots | CMakeLists.txt MATTERLEAST_EXTRA_CA_CERTIFICATES | D | custom build | partial | [Certificate trust](docs/checks/transport.md#certificate-trust), core/src/tls/tests.rs, scripts/check-ca, packaging/verify-portable.py
rejectsEntireInvalidBundle | tests/extra-ca/BundledCaInvalidTest.cpp | D+A | base | partial | [Certificate trust](docs/checks/transport.md#certificate-trust), core/src/tls/tests.rs, scripts/check-ca, packaging/verify-portable.py
trustAndTransport | tests/extra-ca/BundledCaTest.cpp | D+A | base | partial | [Certificate trust](docs/checks/transport.md#certificate-trust), core/src/tls/tests.rs, scripts/check-ca, packaging/verify-portable.py
loadsAndCreatesRealLocalOpusOffer | tests/plugins/CallsGStreamerTest.cpp | D+A | base | deferred | Scope decision, 2026-12-17
missingCallsServerEndpoint | tests/plugins/CallsGStreamerTest.cpp | D+A | base | deferred | Scope decision, 2026-12-17
videoDisabledByServerIsExplained | tests/plugins/CallsGStreamerTest.cpp | D+A | base | deferred | Scope decision, 2026-12-17
realRtcdIncomingVideoInCorrectParticipantTile | tests/plugins/CallsGStreamerTest.cpp | D+A | base | deferred | Scope decision, 2026-12-17
missingSessionIsNotAConnection | tests/plugins/CallsGStreamerTest.cpp | D+A | base | deferred | Scope decision, 2026-12-17
decodesVideoMap | tests/plugins/CallsMediaMapTest.cpp | D+A | base | deferred | Scope decision, 2026-12-17
decodesForwardedSdp | tests/plugins/CallsMediaMapTest.cpp | D+A | base | deferred | Scope decision, 2026-12-17
rejectsAmbiguousScreenIdentity | tests/plugins/CallsMediaMapTest.cpp | D+A | base | deferred | Scope decision, 2026-12-17
rejectsMalformedFrames | tests/plugins/CallsMediaMapTest.cpp | D+A | base | deferred | Scope decision, 2026-12-17
groupTilesAndControls | tests/plugins/CallsWindowTest.cpp | D+A | base | deferred | Scope decision, 2026-12-17
screenStageDoesNotReplaceCameraOrResurrectAfterStop | tests/plugins/CallsWindowTest.cpp | D+A | base | deferred | Scope decision, 2026-12-17
microphoneDeviceSelection | tests/plugins/CallsWindowTest.cpp | D+A | base | deferred | Scope decision, 2026-12-17
cameraControlsAndParticipantVideo | tests/plugins/CallsWindowTest.cpp | D+A | base | deferred | Scope decision, 2026-12-17
responsiveStageAndFailureClose | tests/plugins/CallsWindowTest.cpp | D+A | base | deferred | Scope decision, 2026-12-17
errorAndIdle | tests/plugins/CallsWindowTest.cpp | D+A | base | deferred | Scope decision, 2026-12-17
activatesOnlyDuringHolidaySeason | tests/plugins/SeasonalSnowTest.cpp | D+A | base | deferred | Scope decision, 2026-12-17
schedulesDailyLocalDateCheck | tests/plugins/SeasonalSnowTest.cpp | D+A | base | deferred | Scope decision, 2026-12-17
snowSettingsScaleSizeAndPopulation | tests/plugins/SeasonalSnowTest.cpp | D+A | base | deferred | Scope decision, 2026-12-17
spritesRepeatAndReuseExactlyOneRotationSector | tests/plugins/SeasonalSnowTest.cpp | D+A | base | deferred | Scope decision, 2026-12-17
sharedVisibilityMonitorTracksWindowWithoutPolling | tests/plugins/SeasonalSnowTest.cpp | D+A | base | deferred | Scope decision, 2026-12-17
overlayStaysClickThroughAndCanBeUnloaded | tests/plugins/SeasonalSnowTest.cpp | D+A | base | deferred | Scope decision, 2026-12-17
Setting config/downloadLocation | sources/Settings.h | D+A | base | partial | [Managed downloads](docs/checks/downloads.md), scripts/check-managed
Setting config/downloadAsk | sources/Settings.h | D+A | base | partial | [Managed downloads](docs/checks/downloads.md), scripts/check-managed
Setting config/managedDownloadMaxMB | sources/Settings.h | D+A | base | open | —
Setting config/imagePreviews | sources/Settings.h | D+A | base | open | —
Setting config/directExternalImagePreviews | sources/Settings.h | D+A | base | open | —
Setting config/imageMaxWidth | sources/Settings.h | D+A | base | open | —
Setting config/imageMaxHeight | sources/Settings.h | D+A | base | open | —
Setting composer/sendWithCtrlEnter | sources/Settings.h | D+A | base | partial | [Linux composer](docs/checks/composer.md)
Setting chat/forwardWithPermalink | sources/Settings.h | D+A | base | partial | core/src/forward.rs, [Linux forward](docs/checks/composer.md)
Setting composer/formattingToolbarVisible | sources/Settings.h | D+A | base | partial | [Linux composer](docs/checks/composer.md)
Setting composer/formattingToolbarPinned | sources/Settings.h | D+A | base | partial | [Linux composer](docs/checks/composer.md)
Setting composer/spellCheckEnabled | sources/Settings.h | D+A | base | partial | [Spelling](docs/checks/spelling.md), scripts/check-spelling
Setting composer/spellLanguages | sources/Settings.h | D+A | base | partial | [Spelling](docs/checks/spelling.md), scripts/check-spelling
Setting composer/spellCustomWords | sources/Settings.h | D+A | base | partial | [Spelling](docs/checks/spelling.md), scripts/check-spelling
Setting notifications/channelRootMode | sources/Settings.h | D+A | base | partial | [Device and channel settings](docs/checks/notifications.md)
Setting notifications/channelMentions | sources/Settings.h | D+A | base | partial | [Device and channel settings](docs/checks/notifications.md)
Setting notifications/channelFavorites | sources/Settings.h | D+A | base | partial | [Device and channel settings](docs/checks/notifications.md)
Setting notifications/allChannels | sources/Settings.h | D+A | base | partial | [Device and channel settings](docs/checks/notifications.md)
Setting notifications/followedThreads | sources/Settings.h | D+A | base | partial | [Device and channel settings](docs/checks/notifications.md)
Setting sidebar/showUnreadInCollapsed | sources/Settings.h | D+A | base | open | —
Setting appearance/emojiAnimationMode | sources/Settings.h | D+A | base | open | —
Setting chat/threadRelativeTimestamps | sources/Settings.h | D+A | base | open | —
Setting appearance/interfaceLanguage | sources/Settings.h | D+A | base | open | —
Setting system | sources/Settings.h | D+A | base | open | —
Setting appearance/colorScheme | sources/Settings.h | D+A | base | partial | [appearance](docs/checks/appearance.md), scripts/check-appearance
Setting default | sources/Settings.h | D+A | base | open | —
Setting appearance/customSchemes | sources/Settings.h | D+A | base | partial | [custom palettes](docs/checks/appearance.md#custom-palettes), scripts/check-palettes
Setting appearance/desktopMode | sources/Settings.h | D+A | base | partial | [appearance](docs/checks/appearance.md), scripts/check-appearance
Setting appearance/systemLightScheme | sources/Settings.h | D+A | base | partial | [appearance](docs/checks/appearance.md), scripts/check-appearance
Setting appearance/systemDarkScheme | sources/Settings.h | D+A | base | partial | [appearance](docs/checks/appearance.md), scripts/check-appearance
Setting appearance/chatTheme | sources/Settings.h | D+A | base | partial | [Classic](docs/checks/classic.png) and [bubbles](docs/checks/bubble.png)
Setting modern | sources/Settings.h | D+A | base | open | —
Setting appearance/bubbleColumns | sources/Settings.h | D+A | base | partial | [Text and message layout](docs/checks/appearance.md#text-and-message-layout), scripts/check-typography
Setting appearance/bubbleAllowTrailing | sources/Settings.h | D+A | base | partial | [Text and message layout](docs/checks/appearance.md#text-and-message-layout), scripts/check-typography
Setting font.chat | sources/Settings.h | D+A | base | partial | [Text and message layout](docs/checks/appearance.md#text-and-message-layout), scripts/check-typography
Setting font.interface | sources/Settings.h | D+A | base | partial | [Text and message layout](docs/checks/appearance.md#text-and-message-layout), scripts/check-typography
Setting chat/codeFontFamily | sources/Settings.h | D+A | base | partial | [Text and message layout](docs/checks/appearance.md#text-and-message-layout), scripts/check-typography
Setting emoji/defaultSkinTone | sources/Settings.h | D+A | base | open | —
Setting emoji/defaultGender | sources/Settings.h | D+A | base | open | —
Setting emoji/renderClassicSmileys | sources/Settings.h | D+A | base | open | —
Setting emoji/convertClassicSmileys | sources/Settings.h | D+A | base | open | —
Setting ai/agent/enabled | sources/Settings.h | D+A | base | open | —
Setting ai/agent/command | sources/Settings.h | D+A | base | open | —
Setting ai/agent/arguments | sources/Settings.h | D+A | base | open | —
Setting navigation/threadSidebarFollowsChannel | sources/Settings.h | D+A | base | open | —
Setting navigation/threadSidebarResizeWindow | sources/Settings.h | D+A | base | open | —
Setting sidebar/unreadMode/ignoreWhileFiltering | sources/Settings.h | D+A | base | open | —
Setting sidebar/unreadView/following | sources/Settings.h | D+A | base | partial | [Activity](docs/checks/activity.md), scripts/check-activity
Setting sidebar/unreadView/channels | sources/Settings.h | D+A | base | partial | [Activity](docs/checks/activity.md), scripts/check-activity
Setting sidebar/unreadView/muted | sources/Settings.h | D+A | base | partial | [Activity](docs/checks/activity.md), scripts/check-activity
Setting config/cacheSizeMB | sources/Settings.h | D+A | base | open | —
Setting network/fallback/postSeconds | sources/Settings.h | D+A | base | partial | [Polling](docs/checks/transport.md#http-fallback), core/src/fallback/tests.rs, scripts/check-network
Setting network/fallback/activitySeconds | sources/Settings.h | D+A | base | partial | [Polling](docs/checks/transport.md#http-fallback), core/src/fallback/tests.rs, scripts/check-network
Setting cache/posts/disk/channelIdleHours | sources/Settings.h | D+A | base | open | —
Setting cache/posts/disk/maxMB | sources/Settings.h | D+A | base | open | —
Setting cache/posts/disk/maxPosts | sources/Settings.h | D+A | base | open | —
Setting cache/posts/disk/maxThreadReplies | sources/Settings.h | D+A | base | open | —
Setting cache/posts/disk/maintenanceMinutes | sources/Settings.h | D+A | base | open | —
Setting cache/posts/memory/channelIdleMinutes | sources/Settings.h | D+A | base | open | —
Setting cache/posts/memory/hardMB | sources/Settings.h | D+A | base | open | —
Setting cache/posts/memory/targetMB | sources/Settings.h | D+A | base | open | —
Setting cache/posts/memory/postTtlMinutes | sources/Settings.h | D+A | base | open | —
Setting cache/posts/memory/sweepSeconds | sources/Settings.h | D+A | base | open | —
`Ctrl+W` → Close the active central navigation tab | docs/navigation-shortcuts.md | D | base | partial | [Conversation tabs](docs/checks/navigation.md), scripts/check-tabs
`Ctrl+PgUp` → Activate the previous navigation tab (wrap-around) | docs/navigation-shortcuts.md | D | base | partial | [Conversation tabs](docs/checks/navigation.md), scripts/check-tabs
`Ctrl+PgDn` → Activate the next navigation tab (wrap-around) | docs/navigation-shortcuts.md | D | base | partial | [Conversation tabs](docs/checks/navigation.md), scripts/check-tabs
`Ctrl+Shift+Q` → Quit the application | docs/navigation-shortcuts.md | D | base | partial | scripts/check-exit on Linux, [Quit and recover](docs/checks/navigation.md#quit-and-recover)
GPUI window | README.md | D | base | partial | Linux scripts/smoke and core local_conversation, Mattermost 12.2
Kit themes | README.md | D | base | partial | [appearance](docs/checks/appearance.md), scripts/check-appearance
classic layout | README.md | D | base | open | —
bubbles | README.md | D | base | partial | [Text and message layout](docs/checks/appearance.md#text-and-message-layout), scripts/check-typography
tray | README.md | D | base | partial | [System tray](docs/checks/tray.md), scripts/check-tray
notifications | README.md | D | base | open | —
DEB | README.md | D | base | open | —
RPM | README.md | D | base | open | —
AppImage | README.md | Linux | base | pass | [Linux AppImage](docs/checks/portable.md#linux-appimage), scripts/check-appimage and packaging/verify-portable.py
Installer | docs/windows-auto-update.md | Windows | base | open | —
portable ZIP | docs/windows-auto-update.md | Windows | base | pass | [Windows ZIP](docs/checks/portable.md#windows-zip), packaging/verify-portable.py, scripts/check-window.ps1 and scripts/check-desktop-chat
stable updates | docs/windows-auto-update.md | Windows | base | open | —
nightly updates | docs/windows-auto-update.md | Windows | base | open | —
Touch | docs/android-architecture-plan.md | A | base | deferred | Android deferred, 2026-12-17. Earlier evidence in scripts/android-smoke, API 35 translated ARM64
keyboard | docs/android-architecture-plan.md | A | base | deferred | Android deferred, 2026-12-17. Earlier evidence in scripts/android-smoke, API 35 translated ARM64
lifecycle | docs/android-architecture-plan.md | A | base | deferred | Android deferred, 2026-12-17. Earlier evidence in scripts/android-smoke, API 35 translated ARM64
notifications | docs/android-architecture-plan.md | A | base | deferred | Android deferred, 2026-12-17. Earlier evidence in scripts/android-smoke, API 35 translated ARM64
background | docs/android-architecture-plan.md | A | base | deferred | Android deferred, 2026-12-17. Earlier evidence in scripts/android-smoke, API 35 translated ARM64
custom CA | docs/android-architecture-plan.md | A | base | deferred | Android deferred, 2026-12-17
signed APK | docs/android-architecture-plan.md | A | base | deferred | Android deferred, 2026-12-17
Load plugins | plugins/api | D | SDK | deferred | Scope decision, 2026-12-17
signature enforcement | plugins/api | D | SDK | deferred | Scope decision, 2026-12-17
plugin migration | plugins/api | D | SDK | deferred | Scope decision, 2026-12-17
Audio | plugins/calls-gstreamer | Linux | Calls | deferred | Scope decision, 2026-12-17
video | plugins/calls-gstreamer | Linux | Calls | deferred | Scope decision, 2026-12-17
Audio | sources/mobile | A | Calls | deferred | Scope decision, 2026-12-17
video | sources/mobile | A | Calls | deferred | Scope decision, 2026-12-17
call presentation | sources/mobile | A | Calls | deferred | Scope decision, 2026-12-17
Snow | plugins/seasonal-snow | D | plugin | deferred | Scope decision, 2026-12-17
Delivery indicators | README.md | D+A | base | partial | [Server acceptance](docs/checks/composer.md#server-acceptance), core/src/delivery.rs, scripts/check-delivery
read receipts | README.md | D+A | receipt plugins | deferred | MatterLeast docs/following-attention-read-tracking.md, plugin exception
Password | sources/login | D+A | base | partial | Linux scripts/smoke and core local_conversation, Mattermost 12.2, [native chat check](docs/checks/desktop-chat.md)
token | sources/login | D+A | base | partial | Linux scripts/smoke and core local_conversation, Mattermost 12.2
MFA | sources/login | D+A | server MFA | partial | authentication_code_is_transient, [Authenticator](docs/checks/mfa.md), scripts/check-mfa, scripts/check-login
SSO | sources/login | D+A | base | open | —
expired session | sources/login | D+A | base | partial | scripts/check-session and auth::tests::distinguish_vpn_outage_and_expired_session
session restore | sources/login | D+A | base | partial | [Server management](docs/checks/signin.md#disconnect-and-change-servers), scripts/check-servers, scripts/check-restore and scripts/check-desktop-chat
Teams | README.md | D+A | base | partial | Linux scripts/smoke and core local_conversation, Mattermost 12.2
public channels | README.md | D+A | base | partial | Linux scripts/smoke and core local_conversation, Mattermost 12.2, [Channel browser](docs/checks/discovery.md), scripts/check-discovery, core/src/discover, [native chat check](docs/checks/desktop-chat.md)
private channels | README.md | D+A | base | open | —
DM | README.md | D+A | base | partial | core local_conversation and post_actions, Mattermost 12.2
group DM | README.md | D+A | base | open | —
search | README.md | D+A | base | partial | core local_conversation and post_actions, Mattermost 12.2, [Desktop collections](docs/checks/collections.md), scripts/check-collections and core/src/collections.rs
saved queries | README.md | D+A | base | partial | searches::tests::exercise on Preview 12.2.0
mentions | README.md | D+A | base | partial | [Desktop collections](docs/checks/collections.md), scripts/check-collections and core/src/collections.rs
Activity | README.md | D+A | base | partial | core/src/activity.rs tests for activity snapshots and projection tiers, [Activity](docs/checks/activity.md), scripts/check-activity
Personal | README.md | D+A | base | partial | [Desktop collections](docs/checks/collections.md), scripts/check-collections and core/src/collections.rs
Drafts | README.md | D+A | base | partial | core/src/drafts.rs two clients on Mattermost Preview, failed delete, edits during sync, [two-session recovery](docs/checks/composer.md), scripts/check-drafts, [native chat check](docs/checks/desktop-chat.md)
Saved | README.md | D+A | base | partial | core local_conversation and post_actions, Mattermost 12.2, [Desktop collections](docs/checks/collections.md), scripts/check-collections and core/src/collections.rs
history | README.md | D+A | base | partial | Linux scripts/smoke and core local_conversation, Mattermost 12.2
pagination | README.md | D+A | base | partial | core local_conversation and post_actions, Mattermost 12.2
live posts | README.md | D+A | base | partial | Linux scripts/smoke and core local_conversation, Mattermost 12.2
send | README.md | D+A | base | partial | Linux scripts/smoke and core local_conversation, Mattermost 12.2, [native chat check](docs/checks/desktop-chat.md)
retry | README.md | D+A | base | open | —
edit | README.md | D+A | base | partial | core local_conversation and post_actions, Mattermost 12.2
delete | README.md | D+A | base | partial | core local_conversation and post_actions, Mattermost 12.2
quote | README.md | D+A | base | partial | [quote recovery](docs/checks/composer.md), core/src/quote.rs
forward | README.md | D+A | base | partial | scripts/check-forward, [Linux forwarding](docs/checks/composer.md)
react | README.md | D+A | base | partial | core local_conversation and post_actions, Mattermost 12.2
pin | README.md | D+A | base | partial | core local_conversation and post_actions, Mattermost 12.2
schedule | README.md | D+A | base | partial | core/src/scheduled.rs synthetic server workflow tests, real license pending, [GPUI scheduling](docs/checks/composer.md), scripts/check-scheduled
reminders | README.md | D+A | base | partial | [priority and reminders](docs/checks/composer.md), core/src/attention.rs
priority | README.md | D+A | base | partial | [priority and reminders](docs/checks/composer.md), core/src/attention.rs
voice messages | README.md | D+A | base | partial | [Voice messages](docs/checks/playback.md#voice-messages)
upload | README.md | D+A | base | open | —
download | README.md | D+A | base | partial | [Managed downloads](docs/checks/downloads.md), scripts/check-managed
gallery | README.md | D+A | base | partial | [Gallery](docs/checks/files.md#image-gallery), src/gallery/grid.rs, scripts/check-gallery
playback | README.md | D+A | base | partial | [Inline audio](docs/checks/playback.md), [Video playback](docs/checks/playback.md#video-and-other-codecs)
encrypted cache | README.md | D+A | base | partial | cache_bounds_and_delete, Linux restart smoke
encrypted drafts | README.md | D+A | base | partial | Linux scripts/smoke and core local_conversation, Mattermost 12.2
profile migration | README.md | D+A | base | open | —
rollback | README.md | D+A | base | open | —
Concurrent account tabs | docs/multi-server-workspaces.md | D+A | base | partial | scripts/smoke two-account restart and send isolation on Linux, [Workspace editor](docs/checks/workspaces.md)
Recover interrupted outbox | docs/post-sources | D+A | base | partial | storage recovery and pending_isolation_and_late_error
Virtualized desktop timeline | docs/long-list-architecture.md | D+A | base | partial | prepend_and_append_preserve_reader, page_during_live_traffic
Windows GPUI launch | README.md | Windows | base | partial | GitHub Actions 50028060859 Windows launch
Android custom GPUI backend | docs/android-architecture-plan.md | A | base | deferred | Android deferred, 2026-12-17. Earlier evidence in CI 50028865565 Android build and local scripts/android-smoke
Search for people | docs/channel-discovery.md | D+A | base | partial | directory::tests::exercise, [Direct and group chats](docs/checks/chats.md), scripts/check-chats, core/src/discover/chats
Create public/private channels | docs/channel-discovery.md | D+A | base | partial | directory::tests::exercise, [Channel browser](docs/checks/discovery.md), scripts/check-discovery, core/src/discover
Favorite channel | sources/backend/ConversationsManager.cpp | D+A | categories API | partial | directory::tests::exercise
Mute channel | docs/unread-mode.md | D+A | base | partial | directory::tests::exercise
Mark team read | sources/backend/ConversationsManager.cpp | D+A | mark_read | partial | directory::tests::exercise
File upload and retry | tests/OutboxPostSourceTest.cpp | D+A | files enabled | partial | files::tests::round_trip
Save attachment without overwrite | README.md | D | files enabled | partial | files::tests::round_trip, [Managed downloads](docs/checks/downloads.md), scripts/check-managed
Save all attachments to one folder and cancel remaining transfers | sources/chat-area/post/attachments/AttachmentBatchSave.cpp | D | files enabled | partial | [Batch downloads](docs/checks/downloads.md), scripts/check-batch
Preview PNG, JPEG and text | README.md | D+A | files enabled | partial | files::tests::preview_limits, round_trip
Restore session and unsent draft after Android process death | docs/android-architecture-plan.md | A | Android Keystore | deferred | Android deferred, 2026-12-17. Earlier evidence in scripts/android-smoke API 35 ARM64 translation, exactly one post after restart
Fill a gap larger than one page | docs/long-list-architecture.md | D+A | base | partial | timeline::tests::missing_page recovers 103 posts on Preview
Show post with older and newer context | docs/sidebar-virtual-destinations.md | D+A | base | partial | timeline::tests::exercise and detached_context_can_step_forward_and_back
Restore visible message offset | docs/navigation-tabs.md | D+A | secure storage | partial | restore_existing_anchor_even_when_count_is_unchanged
