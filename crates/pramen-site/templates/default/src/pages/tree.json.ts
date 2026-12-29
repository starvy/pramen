/** Everybody the tree can unfold. Loaded only when somebody does. */
import { members } from '../data.ts';

export const GET = () => new Response(JSON.stringify(members));
