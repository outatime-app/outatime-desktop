import { popupBoards } from './b-popup.mjs';
import { popoverBoards } from './b-popover.mjs';
import { toastBoards } from './b-toast.mjs';
import { settingsBoards } from './b-settings.mjs';
import { brandBoards, componentBoards } from './b-brand.mjs';
export const boards = () => [...popupBoards(), ...popoverBoards(), ...toastBoards(), ...settingsBoards(), ...brandBoards(), ...componentBoards()];
