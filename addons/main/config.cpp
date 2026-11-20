class CfgPatches {
    class glmcp_main {
        name = "GravisLudum Arma 3 MCP Server";
        author = "GravisLudum";
        units[] = {};
        weapons[] = {};
        requiredVersion = 2.22;
        requiredAddons[] = {"A3_Functions_F"};
    };
};

class CfgFunctions {
    class GLMCP {
        tag = "GLMCP";
        class bridge {
            file = "\z\glmcp\addons\main\functions";
            class init { postInit = 1; };
            class exec {};
            class cancel {};
            class sendResult {};
            class sendError {};
            class sendScriptErrors {};
            class formatError {};
            class formatEntries {};
            class cutText {};
            class finishExec {};
            class onScriptError {};
            class checkAborted {};
            class canary {};
            class checkCanary {};
            class isLingering {};
        };
    };
};

// Eden editor: mission event handlers are dropped on these events, so re-register.
class Cfg3DEN {
    class EventHandlers {
        class GLMCP {
            OnMissionNew = "call GLMCP_fnc_init";
            OnMissionLoad = "call GLMCP_fnc_init";
            OnTerrainNew = "call GLMCP_fnc_init";
            OnMissionPreviewEnd = "call GLMCP_fnc_init";
        };
    };
};
