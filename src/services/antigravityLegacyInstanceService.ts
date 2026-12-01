import { invoke } from '@tauri-apps/api/core';
import { createPlatformInstanceService } from './platform/createPlatformInstanceService';

export interface DesktopAccountUsage {
  instanceId: string;
  instanceName: string;
  accountId: string;
  isDefault: boolean;
}

export const listActiveAccounts = () =>
  invoke<DesktopAccountUsage[]>('antigravity_legacy_active_accounts');

const service = createPlatformInstanceService('antigravity_legacy');

export const getInstanceDefaults = service.getInstanceDefaults;
export const listInstances = service.listInstances;
export const createInstance = service.createInstance;
export const updateInstance = service.updateInstance;
export const deleteInstance = service.deleteInstance;
export const startInstance = service.startInstance;
export const stopInstance = service.stopInstance;
export const closeAllInstances = service.closeAllInstances;
export const openInstanceWindow = service.openInstanceWindow;
