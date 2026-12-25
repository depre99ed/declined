import type { Component } from "svelte";
/** Ligne d'un sommaire de réglages (SettingsList). */
export interface SettingItem {
  label: string;
  icon?: Component<any>;
  value?: string;
  sub?: string;
  danger?: boolean;
  onclick: () => void;
}
export interface SettingGroup {
  title?: string;
  items: SettingItem[];
}
