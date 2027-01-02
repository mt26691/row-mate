//! Every kind of node that a tree may hold, with every label that it may have, from PostgreSQL 15 to 19. A kind or a label
//! that is not here means that the server knows something that we do not. Behind each label stands its [`Role`].
//!
//! A new version of PostgreSQL can add a line here only after somebody has looked at what the new part does, and with
//! it in `knowledge/proof/statement_tree.py`. A test compares the two.

macro_rules! labels {
    ($($label:ident)*) => {
        /// Named as the server names them, so that they can be found in its source.
        #[allow(non_camel_case_types)]
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub(crate) enum Label {
            $($label,)*
        }

        impl Label {
            pub fn name(self) -> &'static str {
                let name = match self {
                    $(Self::$label => stringify!($label),)*
                };
                // Some are words of Rust too.
                name.strip_prefix("r#").unwrap_or(name)
            }
        }
    };
}

/// What the value of a label is, and who looks at it.
///
/// Nothing is skipped in silence. The walk of `facts` looks at every node, and what it has not seen at the end makes the
/// statement not known, also if it stands behind a label that should have none. A word where a node belongs does the same.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Role {
    /// It holds an expression or a part of a query, which the walk looks into. So does every label without a role.
    Inside,
    /// The number of a function, which has to be known.
    Function,
    /// The same for the function behind an operator.
    Operator,
    /// A type of which a value is made here. That runs code of the type.
    Makes,
    /// The type of a value that was made before. It sticks to the value.
    Type,
    /// What counts as equal.
    Collation,
    /// The walk reads it by its name.
    Value,

    // The rest says nothing that matters for what a statement reads and shows:
    /// Where it stands in the text.
    Place,
    /// A name. Nothing goes by those that a statement can choose.
    Name,
    /// One of several forms that all count alike.
    Form,
    /// The same once more: another label says it, or the values in the node do.
    Twin,
    /// What cuts a value to a length is a function of its own, or a cast that counts as reading all of it.
    Length,
    /// The server checks it by itself.
    Rights,
    /// Empty, because nothing is planned yet. The walk checks that.
    Plan,
    /// Only a write has it, and that asks in any case.
    Write,
}

macro_rules! role {
    () => {
        Role::Inside
    };
    ($role:ident) => {
        Role::$role
    };
}

macro_rules! kinds {
    ($($kind:ident: $($label:ident $(/$role:ident)?)*;)*) => {
        /// Named as the server names them.
        #[allow(clippy::upper_case_acronyms)]
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub(crate) enum Kind {
            $($kind,)*
        }

        impl Kind {
            #[cfg(test)]
            pub const ALL: &[Self] = &[$(Self::$kind,)*];

            pub fn named(name: &str) -> Option<Self> {
                match name {
                    $(stringify!($kind) => Some(Self::$kind),)*
                    _ => None,
                }
            }

            #[cfg(test)]
            pub fn name(self) -> &'static str {
                match self {
                    $(Self::$kind => stringify!($kind),)*
                }
            }

            /// What a node of this kind may have.
            pub fn labels(self) -> &'static [(Label, Role)] {
                match self {
                    $(Self::$kind => &[$((Label::$label, role!($($role)?)),)*],)*
                }
            }
        }
    };
}

labels! {
    absent_on_null action aggargtypes aggcollid aggdirectargs aggdistinct aggfilter aggfnoid aggkind agglevelsup aggno
    aggorder aggpresorted aggsplit aggstar aggtransno aggtranstype aggtype aggvariadic alias aliascolnames aliasname all
    arbiterElems arbiterWhere arg argisrow argnumber args array_collid array_typeid boolop booltesttype btype canSetTag
    cascaded casecollid casetype checkAsUser child cmptype coalescecollid coalescetype coerce coerceformat coercion
    coercionformat colCollations colMax colMin colTypes colTypmods colcollations coldefexprs colexprs collOid collation
    colnames cols coltypes coltypmods column_name colvalexprs commandType constbyval constcollid constisnull constlen
    constraint constraintDeps consttype consttypmod constvalue content convertformat copiedOrder cteList
    ctecolcollations ctecolnames ctecoltypes ctecoltypmods ctelevelsup ctematerialized ctename ctequery cterecursive
    cterefcount cycle_clause cycle_col_list cycle_mark_collation cycle_mark_column cycle_mark_default cycle_mark_neop
    cycle_mark_type cycle_mark_typmod cycle_mark_value cycle_path_column defresult distinctClause docexpr element_typeid
    elements elemexpr encoding endInRangeFunc endOffset eqop eref errorOnError exclRelIndex exclRelTlist expr
    exprBaseType extraUpdatedCols fieldnum format format_type formatted_expr frameOptions fromlist func
    funccolcollations funccolcount funccollid funccolnames funccoltypes funccoltypmods funcexpr funcformat funcid
    funcordinality funcparams funcresulttype funcretset functions functype funcvariadic groupClause groupClauses
    groupDistinct groupexprs groupingSets hasAggs hasDistinctOn hasForUpdate hasGroupRTE hasModifyingCTE hasRecursive
    hasRowSecurity hasSubLinks hasTargetSRFs hasWindowFuncs hashable hashfuncid havingQual ignore_nulls inFromCl
    inRangeAsc inRangeColl inRangeNullsFirst infercollid inferopclass inh inputcollid inputcollids insertedCols
    isNatural isReturn item_type join_using_alias joinaliasvars joinleftcols joinmergedcols joinrightcols jointree
    jointype kind larg largs lateral limitCount limitOffset limitOption list_end list_start location lockStrength lplan
    matchKind matched mergeActionList mergeJoinCondition mergeTargetRelation mergeUseOuterJoin minmaxcollid minmaxtype
    multidims name negfuncid notnulls ns_names ns_uris nulls_first nulltesttype omit_quotes onConflict onConflictSet
    onConflictWhere on_empty on_error op opcollid operName opfamilies opfuncid opno opnos opresulttype opretset
    orderClause ordinalitycol orig_query r#override paramcollid paramid paramkind paramtype paramtypmod partitionClause
    passing_names passing_values passingvalexprs path path_spec perminfoindex plan polname pushedDown qual quals
    querySource rarg rargs raw_expr rctype refassgnexpr refcollid refcontainertype refelemtype refexpr reflowerindexpr
    refname refrestype refs reftypmod refupperindexpr relabelformat relid relkind rellockmode relname repeatable
    requiredPerms resjunk resname resno resorigcol resorigtbl ressortgroupref result resultRelation resultcollid
    resulttype resulttypmod returning returningList returningNewAlias returningOldAlias reverse_sort rowMarks row_format
    row_typeid rowexpr rplan rtable rtekind rteperminfos rti rtindex runCondition search_breadth_first search_clause
    search_col_list search_seq_column securityQuals security_barrier selectedCols self_reference seqid setOperations
    sortClause sortop startInRangeFunc startOffset stmt_len stmt_location strength subLinkId subLinkType subquery
    subselect tablefunc tablesample targetList testexpr tleSortGroupRef tsmhandler r#type typeId typeMod typid typmod
    unique unique_keys updateColnos updatedCols useOr use_io_coercion use_json_coercion usingClause utilityStmt value
    values_lists varattno varattnosyn varcollid varlevelsup varno varnosyn varnullingrels varreturningtype vartype
    vartypmod waitPolicy winagg wincollid windowClause winfnoid winref winstar wintype withCheckOptions wrapper
}

kinds! {
    AGGREF: aggargtypes/Twin aggcollid/Collation aggdirectargs aggdistinct aggfilter aggfnoid/Function aggkind/Form
        agglevelsup/Form aggno/Plan aggorder aggpresorted/Plan aggsplit/Plan aggstar/Form aggtransno/Plan
        aggtranstype/Plan aggtype/Type aggvariadic/Form args inputcollid/Collation location/Place;
    ALIAS: aliasname/Name colnames/Name;
    ARRAYCOERCEEXPR: arg coerceformat/Form elemexpr location/Place resultcollid/Collation resulttype/Makes
        resulttypmod/Length;
    ARRAYEXPR: array_collid/Collation array_typeid/Type element_typeid/Twin elements list_end/Place list_start/Place
        location/Place multidims/Form;
    BOOLEANTEST: arg booltesttype/Form location/Place;
    BOOLEXPR: args boolop/Form location/Place;
    CASEEXPR: arg args casecollid/Collation casetype/Type defresult location/Place;
    CASETESTEXPR: collation/Collation typeId/Type typeMod/Length;
    CASEWHEN: expr location/Place result;
    COALESCEEXPR: args coalescecollid/Collation coalescetype/Type location/Place;
    COERCETODOMAIN: arg coercionformat/Form location/Place resultcollid/Collation resulttype/Makes resulttypmod/Length;
    COERCEVIAIO: arg coerceformat/Form location/Place resultcollid/Collation resulttype/Makes;
    COLLATEEXPR: arg collOid/Collation location/Place;
    COMMONTABLEEXPR: aliascolnames/Name ctecolcollations/Twin ctecolnames/Name ctecoltypes/Twin ctecoltypmods/Length
        ctematerialized/Form ctename/Value ctequery cterecursive/Value cterefcount/Twin cycle_clause location/Place
        search_clause;
    CONST: constbyval/Form constcollid/Collation constisnull/Twin constlen/Value consttype/Makes consttypmod/Length
        constvalue/Value location/Place;
    CONVERTROWTYPEEXPR: arg convertformat/Form location/Place resulttype/Makes;
    CTECYCLECLAUSE: cycle_col_list/Name cycle_mark_collation/Twin cycle_mark_column/Name cycle_mark_default
        cycle_mark_neop/Operator cycle_mark_type/Twin cycle_mark_typmod/Length cycle_mark_value cycle_path_column/Name
        location/Place;
    CTESEARCHCLAUSE: location/Place search_breadth_first/Form search_col_list/Name search_seq_column/Name;
    DISTINCTEXPR: args inputcollid/Collation location/Place opcollid/Collation opfuncid/Function opno/Operator
        opresulttype/Type opretset/Form;
    FIELDSELECT: arg fieldnum/Form resultcollid/Collation resulttype/Type resulttypmod/Length;
    FROMEXPR: fromlist quals;
    FUNCEXPR: args funccollid/Collation funcformat/Form funcid/Function funcresulttype/Makes funcretset/Form
        funcvariadic/Form inputcollid/Collation location/Place;
    GROUPINGFUNC: agglevelsup/Form args cols/Plan location/Place refs/Twin;
    GROUPINGSET: content/Value kind/Form location/Place;
    INFERENCEELEM: expr infercollid/Write inferopclass/Write;
    JOINEXPR: alias/Name isNatural/Twin join_using_alias/Name jointype/Form larg quals rarg rtindex/Twin
        usingClause/Twin;
    JSONBEHAVIOR: btype/Form coerce/Form expr location/Place;
    JSONCONSTRUCTOREXPR: absent_on_null/Form args coercion format func location/Place orig_query returning r#type/Form
        unique/Form;
    JSONEXPR: collation/Collation column_name/Name format formatted_expr location/Place omit_quotes/Form on_empty
        on_error op/Form passing_names/Name passing_values path_spec returning use_io_coercion/Form
        use_json_coercion/Form wrapper/Form;
    JSONFORMAT: encoding/Form format_type/Form location/Place;
    JSONISPREDICATE: expr exprBaseType/Twin format item_type/Form location/Place unique_keys/Form;
    JSONRETURNING: format typid/Makes typmod/Length;
    JSONTABLEPATH: name/Name value;
    JSONTABLEPATHSCAN: child colMax/Form colMin/Form errorOnError/Form path;
    JSONTABLESIBLINGJOIN: lplan rplan;
    JSONVALUEEXPR: format formatted_expr raw_expr;
    MERGEACTION: commandType/Write matchKind/Write matched/Write r#override/Write qual targetList updateColnos/Write;
    MINMAXEXPR: args inputcollid/Collation location/Place minmaxcollid/Collation minmaxtype/Type op/Form;
    NAMEDARGEXPR: arg argnumber/Form location/Place name/Name;
    NEXTVALUEEXPR: seqid/Form typeId/Type;
    NULLIFEXPR: args inputcollid/Collation location/Place opcollid/Collation opfuncid/Function opno/Operator
        opresulttype/Type opretset/Form;
    NULLTEST: arg argisrow/Form location/Place nulltesttype/Form;
    ONCONFLICTEXPR: action/Write arbiterElems arbiterWhere constraint/Write exclRelIndex/Value exclRelTlist
        lockStrength/Write onConflictSet onConflictWhere;
    OPEXPR: args inputcollid/Collation location/Place opcollid/Collation opfuncid/Function opno/Operator
        opresulttype/Type opretset/Form;
    PARAM: location/Place paramcollid/Collation paramid/Value paramkind/Value paramtype/Makes paramtypmod/Length;
    QUERY: canSetTag/Value commandType/Value constraintDeps/Form cteList distinctClause groupClause groupDistinct/Form
        groupingSets hasAggs/Twin hasDistinctOn/Value hasForUpdate/Value hasGroupRTE/Twin hasModifyingCTE/Twin
        hasRecursive/Twin hasRowSecurity/Twin hasSubLinks/Twin hasTargetSRFs/Twin hasWindowFuncs/Twin havingQual
        isReturn/Form jointree limitCount limitOffset limitOption/Form mergeActionList mergeJoinCondition
        mergeTargetRelation/Write mergeUseOuterJoin/Write onConflict r#override/Write querySource/Form
        resultRelation/Value returningList returningNewAlias/Name returningOldAlias/Name rowMarks rtable rteperminfos
        setOperations sortClause stmt_len/Place stmt_location/Place targetList utilityStmt windowClause
        withCheckOptions;
    RANGETBLENTRY: alias/Name checkAsUser/Rights colcollations/Twin coltypes/Twin coltypmods/Length ctelevelsup/Value
        ctename/Value eref/Name extraUpdatedCols/Write funcordinality/Form functions groupexprs inFromCl/Value inh/Form
        insertedCols/Rights join_using_alias/Name joinaliasvars joinleftcols/Twin joinmergedcols/Twin
        joinrightcols/Twin jointype/Form lateral/Form perminfoindex/Rights relid/Value relkind/Value rellockmode/Form
        requiredPerms/Rights rtekind/Value securityQuals security_barrier/Form selectedCols/Rights self_reference/Twin
        subquery tablefunc tablesample updatedCols/Rights values_lists;
    RANGETBLFUNCTION: funccolcollations/Twin funccolcount/Twin funccolnames/Name funccoltypes/Makes
        funccoltypmods/Length funcexpr funcparams/Plan;
    RANGETBLREF: rtindex/Value;
    RELABELTYPE: arg location/Place relabelformat/Form resultcollid/Collation resulttype/Type resulttypmod/Length;
    ROWCOMPAREEXPR: cmptype/Form inputcollids/Collation largs opfamilies/Twin opnos/Operator rargs rctype/Form;
    ROWMARKCLAUSE: pushedDown/Form rti/Form strength/Form waitPolicy/Form;
    ROWEXPR: args colnames/Name location/Place row_format/Form row_typeid/Type;
    RTEPERMISSIONINFO: checkAsUser/Rights inh/Rights insertedCols/Rights relid/Rights requiredPerms/Rights
        selectedCols/Rights updatedCols/Rights;
    SCALARARRAYOPEXPR: args hashfuncid/Plan inputcollid/Collation location/Place negfuncid/Plan opfuncid/Function
        opno/Operator useOr/Form;
    SETOPERATIONSTMT: all/Value colCollations/Collation colTypes/Twin colTypmods/Length groupClauses larg op/Value rarg;
    SORTGROUPCLAUSE: eqop/Operator hashable/Form nulls_first/Form reverse_sort/Form sortop/Operator
        tleSortGroupRef/Value;
    SQLVALUEFUNCTION: location/Place op/Form r#type/Type typmod/Length;
    SUBLINK: location/Place operName/Name subLinkId/Value subLinkType/Value subselect testexpr;
    SUBSCRIPTINGREF: refassgnexpr refcollid/Collation refcontainertype/Twin refelemtype/Twin refexpr reflowerindexpr
        refrestype/Type reftypmod/Length refupperindexpr;
    TABLEFUNC: colcollations/Twin coldefexprs colexprs colnames/Name coltypes/Makes coltypmods/Length colvalexprs
        docexpr functype/Form location/Place notnulls/Form ns_names/Name ns_uris ordinalitycol/Form passingvalexprs
        plan rowexpr;
    TABLESAMPLECLAUSE: args repeatable tsmhandler/Function;
    TARGETENTRY: expr resjunk/Value resname/Name resno/Value resorigcol/Twin resorigtbl/Twin ressortgroupref/Value;
    VAR: location/Place varattno/Value varattnosyn/Name varcollid/Collation varlevelsup/Value varno/Value varnosyn/Name
        varnullingrels/Form varreturningtype/Form vartype/Type vartypmod/Length;
    WINDOWCLAUSE: copiedOrder/Twin endInRangeFunc/Function endOffset frameOptions/Form inRangeAsc/Form inRangeColl/Form
        inRangeNullsFirst/Form name/Name orderClause partitionClause refname/Name runCondition/Plan
        startInRangeFunc/Function startOffset winref/Value;
    WINDOWFUNC: aggfilter args ignore_nulls/Form inputcollid/Collation location/Place runCondition/Plan winagg/Form
        wincollid/Collation winfnoid/Function winref/Value winstar/Form wintype/Type;
    WITHCHECKOPTION: cascaded/Write kind/Write polname/Name qual relname/Name;
}
