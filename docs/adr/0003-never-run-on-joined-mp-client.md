# Never listen or execute on a Game client joined to someone else's server

When the Instance is a Game client in multiplayer that is not the server (`isMultiplayer && !isServer`), the Extension refuses to execute anything. Running arbitrary SQF on a client connected to another person's server would let the bridge act on a mission the user does not own. Running code on specific clients is left to a future Zeus phase, which would go through the server (`remoteExec`), not through client Instances.
