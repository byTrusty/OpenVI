import { createContext } from 'react';

/** The currently opened install, shared with viewer export controls. */
export const GameRootContext = createContext<string | null>(null);
